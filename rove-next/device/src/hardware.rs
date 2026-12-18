//! The real audio and MIDI devices behind the Settings screen.
//!
//! Lives on the UI thread (audio streams are not `Send` on every platform).
//! Changing a device opens the new stream first with a fresh ring, hands
//! the ring's other end to the render thread, then drops the old stream:
//! a device that will not open leaves the old one playing.
use crate::{
    audio::{self, Input, InputChannels, Output},
    control::DeviceControl,
    handle::Swap,
    midi,
    worker::{Command, DeviceCounters},
    INPUT_RING_SAMPLES, RING_SAMPLES,
};
use std::sync::{mpsc::Sender, Arc};

pub struct Devices {
    pub output: Option<Output>,
    pub input: Option<Input>,
    pub midi: Option<midi::Inputs>,
    counters: Arc<DeviceCounters>,
    swaps: Sender<Swap>,
    commands: Sender<Command>,
}

impl Devices {
    pub fn new(
        counters: Arc<DeviceCounters>,
        swaps: Sender<Swap>,
        commands: Sender<Command>,
    ) -> Self {
        Self {
            output: None,
            input: None,
            midi: None,
            counters,
            swaps,
            commands,
        }
    }
}

/// What the status line says about an output.
pub fn output_label(output: &Output) -> String {
    format!("{} ({} ch)", output.device, output.channels)
}

impl DeviceControl for Devices {
    fn outputs(&self) -> Vec<String> {
        audio::device_names(true)
    }

    fn inputs(&self) -> Vec<String> {
        audio::device_names(false)
    }

    fn midi_ports(&self) -> Vec<String> {
        self.midi
            .as_ref()
            .map(midi::Inputs::names)
            .unwrap_or_default()
    }

    fn set_output(&mut self, name: &str) -> Result<String, String> {
        let (producer, consumer) = rtrb::RingBuffer::new(RING_SAMPLES);
        let output = audio::open(name, consumer, Arc::clone(&self.counters))?;
        self.swaps
            .send(Swap::Output(producer))
            .map_err(|_| "the render thread has stopped")?;
        let label = output_label(&output);
        self.output = Some(output);
        Ok(label)
    }

    fn set_input(&mut self, name: &str, channels: &str) -> Result<String, String> {
        if channels == "off" {
            let _ = self.swaps.send(Swap::Input(None));
            self.input = None;
            let _ = self.commands.send(Command::InputDevice(String::new()));
            return Ok("Input off".into());
        }
        let parsed = InputChannels::parse(channels)
            .ok_or_else(|| format!("{channels}: use 1, 2, 1-2, 3-4..."))?;
        let (producer, consumer) = rtrb::RingBuffer::new(INPUT_RING_SAMPLES);
        let input = audio::open_input(name, producer, parsed, Arc::clone(&self.counters))?;
        self.swaps
            .send(Swap::Input(Some(consumer)))
            .map_err(|_| "the render thread has stopped")?;
        let label = format!("{} (input {channels})", input.device);
        let _ = self.commands.send(Command::InputDevice(label.clone()));
        self.input = Some(input);
        Ok(label)
    }
}
