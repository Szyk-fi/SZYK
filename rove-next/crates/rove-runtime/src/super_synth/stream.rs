//! Super Synth adapter for the existing ROV1/ROV2 preview stream.
use super::{Layer, Macro, SuperSynth};
use crate::{
    cartridge_store::Store,
    launcher_view,
    registry::Registry,
    stream::{self, Error, Pull, FRAMES, PACKET_BYTES},
};
use rove_sdk::TARGET;

#[derive(Clone, Copy)]
enum Target {
    Parameter(u64, &'static str),
    Enabled(Layer),
    Master,
}

pub struct Input {
    pub id: String,
    pub label: &'static str,
    pub unit: &'static str,
    pub normalized: f32,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub logarithmic: bool,
    target: Target,
}

pub struct Stream<'a> {
    registry: &'a Registry,
    synth: SuperSynth,
    inputs: Vec<Input>,
}

fn error(e: impl core::fmt::Debug) -> Error {
    Error::Rack(format!("{e:?}"))
}

impl<'a> Stream<'a> {
    pub fn new(registry: &'a Registry, store: &Store) -> Result<Self, Error> {
        let synth = SuperSynth::new(registry, store).map_err(error)?;
        let mut inputs = Vec::new();
        for layer in [Layer::Modal, Layer::Phase, Layer::String] {
            let id = layer.id();
            let value = f32::from(u8::from(layer == Layer::Modal));
            inputs.push(Input {
                id: format!("{id}.enabled"),
                label: "Layer enabled",
                unit: "index",
                normalized: value,
                value,
                min: 0.0,
                max: 1.0,
                logarithmic: false,
                target: Target::Enabled(layer),
            });
        }
        for id in 0..7 {
            let state = synth.host().state(id).ok_or(Error::InvalidCommand)?;
            for c in launcher_view::controls(state) {
                inputs.push(Input {
                    id: format!("{id}.{}", c.id),
                    label: c.label,
                    unit: c.unit,
                    normalized: c.normalized,
                    value: c.value,
                    min: c.min,
                    max: c.max,
                    logarithmic: matches!(c.scale, rove_core::Scale::Logarithmic),
                    target: Target::Parameter(id, c.id),
                });
            }
        }
        let value = synth.host().master_level();
        inputs.push(Input {
            id: "master.level".into(),
            label: "Master",
            unit: "linear",
            normalized: value,
            value,
            min: 0.0,
            max: 1.0,
            logarithmic: false,
            target: Target::Master,
        });
        Ok(Self {
            registry,
            synth,
            inputs,
        })
    }

    pub fn inputs(&self) -> &[Input] {
        &self.inputs
    }

    pub fn workspace(&self) -> &SuperSynth {
        &self.synth
    }
}

impl Pull for Stream<'_> {
    fn command(&mut self, command: &str) -> Result<(), Error> {
        let mut fields = command.split_ascii_whitespace();
        if fields.next() != Some("block") {
            return Err(Error::InvalidCommand);
        }
        let notes = stream::parse_notes(fields.next().ok_or(Error::InvalidCommand)?)?;
        let mut changes = Vec::with_capacity(self.inputs.len());
        // Parse and validate the entire request before any engine changes.
        for field in fields {
            let (id, value) = field.split_once('=').ok_or(Error::InvalidCommand)?;
            let n: f32 = value.parse().map_err(|_| Error::InvalidCommand)?;
            let index = self
                .inputs
                .iter()
                .position(|input| input.id == id)
                .ok_or(Error::InvalidCommand)?;
            if !(0.0..=1.0).contains(&n)
                || (matches!(self.inputs[index].target, Target::Enabled(_)) && n != 0.0 && n != 1.0)
                || changes.iter().any(|&(i, _)| i == index)
            {
                return Err(Error::InvalidCommand);
            }
            changes.push((index, n));
        }
        // Parameters before subscriptions, so newly triggered voices see
        // the intended timbre. Unchanged snapshot values do not restart ramps.
        for &(index, value) in &changes {
            let input = &mut self.inputs[index];
            if input.normalized == value {
                continue;
            }
            match input.target {
                Target::Parameter(id, key) => {
                    self.synth
                        .set_control(self.registry, id, key, value)
                        .map_err(error)?;
                    input.value = self
                        .synth
                        .host()
                        .state(id)
                        .and_then(|state| state.get(key))
                        .ok_or(Error::InvalidCommand)?;
                }
                Target::Master => {
                    self.synth
                        .set_macro(self.registry, Macro::Master, value)
                        .map_err(error)?;
                    input.value = self.synth.host().master_level();
                }
                Target::Enabled(_) => continue,
            }
            input.normalized = value;
        }
        // Disconnect removed destinations before applying the new chord.
        // Connect newly enabled destinations only after the bus holds the
        // new snapshot: otherwise the host replays the stale chord.
        for &(index, value) in &changes {
            let input = &mut self.inputs[index];
            if let Target::Enabled(layer) = input.target {
                if value == 0.0 && input.normalized != value {
                    self.synth.set_layer_enabled(layer, false).map_err(error)?;
                    input.normalized = value;
                    input.value = value;
                }
            }
        }
        self.synth.notes(notes).map_err(error)?;
        for (index, value) in changes {
            let input = &mut self.inputs[index];
            if let Target::Enabled(layer) = input.target {
                if value == 1.0 && input.normalized != value {
                    self.synth.set_layer_enabled(layer, true).map_err(error)?;
                    input.normalized = value;
                    input.value = value;
                }
            }
        }
        Ok(())
    }

    fn render(&mut self, packet: &mut [u8; PACKET_BYTES]) -> Result<(), Error> {
        let mut left = [0.0; FRAMES];
        let mut right = [0.0; FRAMES];
        let mut cv = [0.0; FRAMES];
        for ((l, r), c) in left
            .chunks_mut(TARGET.max_frames)
            .zip(right.chunks_mut(TARGET.max_frames))
            .zip(cv.chunks_mut(TARGET.max_frames))
        {
            self.synth.render(l, r).map_err(error)?;
            c.fill(
                self.synth
                    .host()
                    .modulation_value(6, "envelope")
                    .map_err(error)?,
            );
        }
        stream::pack_pcm(packet, left, right, cv);
        Ok(())
    }
}
