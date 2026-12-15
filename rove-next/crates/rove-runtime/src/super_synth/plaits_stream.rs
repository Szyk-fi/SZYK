//! Selectable Plaits layers using the existing bounded preview protocol.
use crate::{
    app_host::Host,
    cartridge_store::Store,
    launcher_view,
    registry::Registry,
    stream::{self, Error, Pull, FRAMES, PACKET_BYTES},
};
use rove_sdk::TARGET;

pub struct Session<'a> {
    registry: &'a Registry,
    host: Host,
    layers: usize,
}

fn error(e: impl core::fmt::Debug) -> Error {
    Error::Rack(format!("{e:?}"))
}

pub fn parse_slots(text: &str) -> Result<Vec<usize>, Error> {
    let mut slots = Vec::new();
    for field in text.split(',') {
        if slots.len() == super::plaits::MAX_LAYERS {
            return Err(Error::InvalidCommand);
        }
        let index = field.parse::<usize>().map_err(|_| Error::InvalidCommand)?;
        if index >= super::plaits::SLOTS.len() {
            return Err(Error::InvalidCommand);
        }
        slots.push(index);
    }
    Ok(slots)
}

impl<'a> Session<'a> {
    pub fn new(registry: &'a Registry, store: &Store, slots: &[usize]) -> Result<Self, Error> {
        let host = super::plaits::build(registry, store, slots).map_err(error)?;
        Ok(Self {
            registry,
            host,
            layers: slots.len(),
        })
    }

    pub fn host(&self) -> &Host {
        &self.host
    }

    pub fn describe(&self) -> Result<(), Error> {
        println!("domain\taudio");
        for (id, package, _, _, _, _, _) in self.host.instances() {
            println!("page\t{id}\t{}", package.title());
            if (id as usize) < self.layers {
                let enabled = u8::from(id == 0);
                println!("control\t{id}.enabled\tLayer enabled\tindex\t{enabled}\t{enabled}\t0\t1\tLinear");
            }
            let state = self.host.state(id).ok_or(Error::InvalidCommand)?;
            for c in launcher_view::controls(state) {
                println!(
                    "control\t{id}.{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    c.id,
                    c.label,
                    c.unit,
                    c.value,
                    c.normalized,
                    c.min,
                    c.max,
                    if matches!(c.scale, rove_core::Scale::Logarithmic) {
                        "Logarithmic"
                    } else {
                        "Linear"
                    }
                );
            }
        }
        let master = self.host.master_level();
        println!("page\tmaster\tMaster");
        println!("control\tmaster.level\tMaster\tlinear\t{master}\t{master}\t0\t1\tLinear");
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Change<'a> {
    Enabled(u64, bool),
    Control(u64, &'a str, f32),
    Master(f32),
}

impl Pull for Session<'_> {
    fn command(&mut self, command: &str) -> Result<(), Error> {
        let mut fields = command.split_ascii_whitespace();
        if fields.next() != Some("block") {
            return Err(Error::InvalidCommand);
        }
        let notes = stream::parse_notes(fields.next().ok_or(Error::InvalidCommand)?)?;
        let mut seen = std::collections::BTreeSet::new();
        let mut changes = Vec::new();
        for field in fields {
            let (key, text) = field.split_once('=').ok_or(Error::InvalidCommand)?;
            let n = text.parse::<f32>().map_err(|_| Error::InvalidCommand)?;
            if !(0.0..=1.0).contains(&n) || !seen.insert(key) {
                return Err(Error::InvalidCommand);
            }
            let (id, control) = key.split_once('.').ok_or(Error::InvalidCommand)?;
            if key == "master.level" {
                changes.push(Change::Master(n));
                continue;
            }
            let instance = id.parse::<u64>().map_err(|_| Error::InvalidCommand)?;
            if instance.to_string() != id {
                return Err(Error::InvalidCommand);
            }
            let id = instance;
            let state = self.host.state(id).ok_or(Error::InvalidCommand)?;
            if control == "enabled" {
                if id >= self.layers as u64 || (n != 0.0 && n != 1.0) {
                    return Err(Error::InvalidCommand);
                }
                changes.push(Change::Enabled(id, n == 1.0));
            } else {
                let p = state
                    .descriptor()
                    .control(control)
                    .ok_or(Error::InvalidCommand)?
                    .parameter;
                let value = p.from_normalized(n).map_err(|_| Error::InvalidCommand)?;
                if state.get(control) != Some(value) {
                    changes.push(Change::Control(id, control, n));
                }
            }
        }
        for change in &changes {
            match *change {
                Change::Control(id, key, n) => {
                    self.host.set(self.registry, id, key, n).map_err(error)?
                }
                Change::Master(n) => self.host.master(n).map_err(error)?,
                Change::Enabled(id, false) => {
                    self.host.performance_target(id, false).map_err(error)?
                }
                Change::Enabled(_, true) => {}
            }
        }
        self.host.performance_notes(notes).map_err(error)?;
        for change in changes {
            if let Change::Enabled(id, true) = change {
                self.host.performance_target(id, true).map_err(error)?;
            }
        }
        Ok(())
    }

    fn render(&mut self, packet: &mut [u8; PACKET_BYTES]) -> Result<(), Error> {
        let mut left = [0.0; FRAMES];
        let mut right = [0.0; FRAMES];
        for (l, r) in left
            .chunks_mut(TARGET.max_frames)
            .zip(right.chunks_mut(TARGET.max_frames))
        {
            self.host.render(l, r).map_err(error)?;
        }
        stream::pack_pcm(packet, left, right, [0.0; FRAMES]);
        Ok(())
    }
}
