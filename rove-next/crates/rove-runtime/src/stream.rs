//! Persistent pull-based preview session. IPC and control preparation stay off
//! the device callback. This is a simulator transport, not a hard RT service.
use crate::{
    cartridge_store::Store,
    launcher::{self, Launcher},
    registry::Registry,
};
use rove_sdk::{midi::NoteEvent, TARGET};
use std::io::{self, BufRead, Read, Write};

pub const FRAMES: usize = 1024;
pub const PACKET_BYTES: usize = 4 + FRAMES * 12;
const MAX_COMMAND: usize = 4096;

#[derive(Debug)]
pub enum Error {
    Launcher(launcher::Error),
    InvalidCommand,
    Rack(String),
    Io(io::Error),
}

pub struct Stream<'a> {
    registry: &'a Registry,
    host: Launcher,
    instance: u64,
    keys: [u8; 128],
    values: Vec<(&'static str, f32)>,
    cv: bool,
    gate: Option<&'static str>,
    cv_output: Option<&'static str>,
    instrument: bool,
    effect: bool,
    phase: f64,
    amplitude: f32,
}

impl<'a> Stream<'a> {
    pub fn new(
        registry: &'a Registry,
        store: &Store,
        id: &str,
        release: u32,
    ) -> Result<Self, Error> {
        let mut host = Launcher::new(TARGET);
        let instance = host
            .launch(registry, store, id, release)
            .map_err(Error::Launcher)?;
        let state = host.state(instance).ok_or(Error::InvalidCommand)?;
        let descriptor = state.descriptor();
        let values = state.values().collect();
        let ports = state.signal_ports();
        let cv = ports.is_some();
        let gate = ports
            .and_then(|p| {
                p.inputs
                    .iter()
                    .find(|p| p.kind == rove_sdk::signal::Kind::Gate)
            })
            .map(|p| p.id);
        let cv_output = ports.and_then(|p| p.outputs.first()).map(|p| p.id);
        Ok(Self {
            registry,
            host,
            instance,
            keys: [0; 128],
            values,
            cv,
            gate,
            cv_output,
            instrument: descriptor.note_input,
            effect: descriptor.audio_input,
            phase: 0.0,
            amplitude: 0.0,
        })
    }

    /// One snapshot per pull. Missing controls retain their last values.
    /// Validate every field before changing the engine. A processor failure
    /// terminates the stream rather than continuing with ambiguous settings.
    pub fn command(&mut self, command: &str) -> Result<(), Error> {
        let mut fields = command.split_ascii_whitespace();
        if fields.next() != Some("block") {
            return Err(Error::InvalidCommand);
        }
        let notes = fields.next().ok_or(Error::InvalidCommand)?;
        let keys = parse_notes(notes)?;
        let state = self
            .host
            .state(self.instance)
            .ok_or(Error::InvalidCommand)?;
        let mut updates = Vec::new();
        for field in fields {
            let (id, value) = field.split_once('=').ok_or(Error::InvalidCommand)?;
            let n: f32 = value.parse().map_err(|_| Error::InvalidCommand)?;
            if !(0.0..=1.0).contains(&n) {
                return Err(Error::InvalidCommand);
            }
            let p = state
                .descriptor()
                .control(id)
                .ok_or(Error::InvalidCommand)?
                .parameter;
            let value = p.from_normalized(n).map_err(|_| Error::InvalidCommand)?;
            let index = self
                .values
                .iter()
                .position(|(key, _)| *key == id)
                .ok_or(Error::InvalidCommand)?;
            if updates.iter().any(|&(i, _)| i == index) {
                return Err(Error::InvalidCommand);
            }
            updates.push((index, value));
        }
        for (index, value) in updates {
            let (id, previous) = self.values[index];
            if value != previous {
                self.host
                    .set_control(self.registry, self.instance, id, value)
                    .map_err(Error::Launcher)?;
                self.values[index].1 = value;
            }
        }
        if self.instrument {
            for (i, (&old, &new)) in self.keys.iter().zip(&keys).enumerate() {
                if old != new {
                    let event = if new != 0 {
                        NoteEvent::On {
                            channel: 0,
                            key: i as u8,
                            velocity: new,
                        }
                    } else {
                        NoteEvent::Off {
                            channel: 0,
                            key: i as u8,
                        }
                    };
                    self.host.note(event).map_err(Error::Launcher)?;
                }
            }
        }
        if let Some(gate) = self.gate {
            self.host
                .signal_input(
                    gate,
                    if keys.iter().any(|&v| v != 0) {
                        1.0
                    } else {
                        0.0
                    },
                )
                .map_err(Error::Launcher)?;
        }
        self.keys = keys;
        Ok(())
    }

    pub fn render(&mut self, packet: &mut [u8; PACKET_BYTES]) -> Result<(), Error> {
        let mut left = [0.0; FRAMES];
        let mut right = [0.0; FRAMES];
        let mut cv = [0.0; FRAMES];
        if self.effect {
            let note = self.keys.iter().position(|&v| v != 0);
            let target = note.map_or(0.0, |key| 0.2 * f32::from(self.keys[key]) / 127.0);
            let hz = 440.0 * 2.0_f64.powf((note.unwrap_or(69) as f64 - 69.0) / 12.0);
            let increment = hz / f64::from(TARGET.sample_rate);
            for (l, r) in left.iter_mut().zip(&mut right) {
                self.amplitude += (target - self.amplitude) * 0.005;
                *l = self.amplitude * (core::f64::consts::TAU * self.phase).sin() as f32;
                *r = *l;
                self.phase = (self.phase + increment).fract();
            }
        }
        let block = if self.cv { 1 } else { TARGET.max_frames };
        for ((l, r), c) in left
            .chunks_mut(block)
            .zip(right.chunks_mut(block))
            .zip(cv.chunks_mut(block))
        {
            self.host.process(l, r).map_err(Error::Launcher)?;
            if let Some(output) = self.cv_output {
                c.fill(self.host.signal_output(output).map_err(Error::Launcher)?);
            }
        }
        pack_pcm(packet, left, right, cv);
        Ok(())
    }
}

pub(crate) fn parse_notes(notes: &str) -> Result<[u8; 128], Error> {
    let mut keys = [0; 128];
    if notes != "-" {
        for note in notes.split(',') {
            let (key, velocity) = note.split_once(':').unwrap_or((note, "110"));
            let key: usize = key.parse().map_err(|_| Error::InvalidCommand)?;
            let velocity: u8 = velocity.parse().map_err(|_| Error::InvalidCommand)?;
            let held = keys.get_mut(key).ok_or(Error::InvalidCommand)?;
            if *held != 0 || !(1..=127).contains(&velocity) {
                return Err(Error::InvalidCommand);
            }
            *held = velocity;
        }
    }
    Ok(keys)
}

pub(crate) fn pack_pcm(
    packet: &mut [u8; PACKET_BYTES],
    left: [f32; FRAMES],
    right: [f32; FRAMES],
    cv: [f32; FRAMES],
) {
    packet[..4].copy_from_slice(b"ROV1");
    for (bytes, ((l, r), c)) in packet[4..]
        .as_chunks_mut::<12>()
        .0
        .iter_mut()
        .zip(left.into_iter().zip(right).zip(cv))
    {
        for (field, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([l, r, c]) {
            field.copy_from_slice(&value.to_le_bytes());
        }
    }
}

pub trait Pull {
    fn command(&mut self, command: &str) -> Result<(), Error>;
    fn render(&mut self, packet: &mut [u8; PACKET_BYTES]) -> Result<(), Error>;
}

impl Pull for Stream<'_> {
    fn command(&mut self, command: &str) -> Result<(), Error> {
        Stream::command(self, command)
    }

    fn render(&mut self, packet: &mut [u8; PACKET_BYTES]) -> Result<(), Error> {
        Stream::render(self, packet)
    }
}

/// Fixed-size response per command; no uncontrolled producer or queue.
/// EOF/quit closes the stream. Invalid input fails closed.
pub fn serve(
    mut stream: impl Pull,
    mut input: impl BufRead,
    mut output: impl Write,
) -> Result<(), Error> {
    let mut line = Vec::with_capacity(MAX_COMMAND + 1);
    let mut packet = [0; PACKET_BYTES];
    let mut analysis = crate::stream_analysis::Analysis::new().ok_or(Error::InvalidCommand)?;
    let mut bins = [0; crate::stream_analysis::ANALYSIS_BYTES];
    loop {
        line.clear();
        let read = input
            .by_ref()
            .take((MAX_COMMAND + 1) as u64)
            .read_until(b'\n', &mut line)
            .map_err(Error::Io)?;
        if read == 0 {
            return Ok(());
        }
        if read > MAX_COMMAND || line.last() != Some(&b'\n') {
            return Err(Error::InvalidCommand);
        }
        let text = std::str::from_utf8(&line).map_err(|_| Error::InvalidCommand)?;
        if text.trim() == "quit" {
            return Ok(());
        }
        // V1 remains available to older clients. V2 adds fixed-size FFT data.
        let extended = text.starts_with("block2 ");
        if extended {
            stream.command(&format!("block {}", &text[7..]))?;
        } else {
            stream.command(text)?;
        }
        stream.render(&mut packet)?;
        if extended {
            analysis
                .encode(&packet, &mut bins)
                .ok_or(Error::InvalidCommand)?;
            packet[..4].copy_from_slice(b"ROV2");
        }
        output.write_all(&packet).map_err(Error::Io)?;
        if extended {
            output.write_all(&bins).map_err(Error::Io)?;
        }
        output.flush().map_err(Error::Io)?;
    }
}
