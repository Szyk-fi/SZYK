//! Single-cartridge preview engine, owned by the synchronous simulator host.
use crate::registry::{Registry, RegistryError, State};
use rove_audio::output::OutputProtection;
use rove_sdk::{
    midi::NoteEvent, percussion::Strike, signal::SignalProcessor, AudioConfig, PrepareError,
    Processor,
};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Registry(RegistryError),
    Prepare(PrepareError),
    InvalidControl,
    InvalidPort,
    InvalidBlock,
    Rejected,
    WrongDomain,
}

pub(crate) enum Engine {
    Audio {
        processor: Box<dyn Processor>,
        guard: OutputProtection,
        accepts_notes: bool,
        accepts_audio: bool,
    },
    Signal {
        processor: Box<dyn SignalProcessor>,
        inputs: Vec<f32>,
        outputs: Vec<f32>,
    },
}

impl Engine {
    pub(crate) fn prepare(
        registry: &Registry,
        state: &State,
        config: AudioConfig,
    ) -> Result<Self, Error> {
        if !(8000..=192000).contains(&config.sample_rate)
            || !(1..=4096).contains(&config.max_frames)
        {
            return Err(Error::Prepare(PrepareError::InvalidConfig));
        }
        if let Some(ports) = state.signal_ports() {
            let mut processor = registry
                .instantiate_signal(state)
                .map_err(Error::Registry)?;
            processor.prepare(config).map_err(Error::Prepare)?;
            if processor.inputs() != ports.inputs || processor.outputs() != ports.outputs {
                return Err(Error::InvalidPort);
            }
            return Ok(Self::Signal {
                processor,
                inputs: vec![0.0; ports.inputs.len()],
                outputs: vec![0.0; ports.outputs.len()],
            });
        }
        let mut processor = registry.instantiate(state).map_err(Error::Registry)?;
        processor.prepare(config).map_err(Error::Prepare)?;
        let mut guard = OutputProtection::new(0.95).ok_or(Error::InvalidBlock)?;
        guard.prepare(config).map_err(Error::Prepare)?;
        Ok(Self::Audio {
            processor,
            guard,
            accepts_notes: state.descriptor().note_input,
            accepts_audio: state.descriptor().audio_input,
        })
    }

    pub(crate) fn control(&mut self, id: u32, value: f32) -> Result<(), Error> {
        let accepted = match self {
            Self::Audio { processor, .. } => processor.set_parameter(id, value),
            Self::Signal { processor, .. } => processor.set_control(id, value),
        };
        if accepted {
            Ok(())
        } else {
            Err(Error::Rejected)
        }
    }

    pub(crate) fn supports_modulation(&self, id: u32) -> bool {
        matches!(self, Self::Audio { processor, .. } if processor.supports_modulation(id))
    }

    pub(crate) fn modulation(&mut self, id: u32, offset: f32) -> Result<(), Error> {
        if let Self::Audio { processor, .. } = self {
            if processor.supports_modulation(id) && processor.set_modulation(id, offset) {
                return Ok(());
            }
        }
        Err(Error::Rejected)
    }

    pub(crate) fn supports_percussion(&self) -> bool {
        matches!(self, Self::Audio { processor, .. } if processor.supports_percussion())
    }

    pub(crate) fn percussion(&mut self, strike: Strike) -> Result<(), Error> {
        if let Self::Audio { processor, .. } = self {
            if strike.valid() && processor.supports_percussion() && processor.percussion(strike) {
                return Ok(());
            }
        }
        Err(Error::Rejected)
    }

    pub(crate) fn note(&mut self, event: NoteEvent) -> Result<(), Error> {
        match self {
            Self::Audio {
                processor,
                accepts_notes: true,
                ..
            } if event.valid() => {
                if processor.note(event) {
                    Ok(())
                } else {
                    Err(Error::Rejected)
                }
            }
            _ => Err(Error::Rejected),
        }
    }

    pub(crate) fn input(&mut self, name: &str, value: f32) -> Result<(), Error> {
        let Self::Signal {
            processor, inputs, ..
        } = self
        else {
            return Err(Error::WrongDomain);
        };
        let index = processor
            .inputs()
            .iter()
            .position(|p| p.id == name && p.kind.accepts(value))
            .ok_or(Error::InvalidPort)?;
        inputs[index] = value;
        Ok(())
    }

    /// Hand a track to a processor slot (see Processor::load).
    /// A copy of one of the processor's slots, for saving.
    pub(crate) fn export(&self, slot: u32) -> Option<rove_sdk::media::Track> {
        match self {
            Self::Audio { processor, .. } => processor.export(slot),
            Self::Signal { .. } => None,
        }
    }

    pub(crate) fn load(
        &mut self,
        slot: u32,
        track: rove_sdk::media::Shared,
    ) -> Result<Option<rove_sdk::media::Shared>, Error> {
        match self {
            Self::Audio { processor, .. } => {
                processor.load(slot, track).map_err(|_| Error::Rejected)
            }
            Self::Signal { .. } => Err(Error::Rejected),
        }
    }

    /// A processor's own status report; signal cartridges have none.
    pub(crate) fn report(&self, id: u32) -> Option<f32> {
        match self {
            Self::Audio { processor, .. } => processor.report(id),
            Self::Signal { .. } => None,
        }
    }

    pub(crate) fn output(&self, name: &str) -> Result<f32, Error> {
        let Self::Signal {
            processor, outputs, ..
        } = self
        else {
            return Err(Error::WrongDomain);
        };
        let index = processor
            .outputs()
            .iter()
            .position(|p| p.id == name)
            .ok_or(Error::InvalidPort)?;
        outputs.get(index).copied().ok_or(Error::InvalidPort)
    }

    /// Synchronous preview step. Signal cartridges emit no audible audio.
    pub(crate) fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        match self {
            Self::Audio {
                processor,
                guard,
                accepts_audio,
                ..
            } => {
                if !*accepts_audio {
                    left.fill(0.0);
                    right.fill(0.0);
                } else {
                    for sample in left.iter_mut().chain(right.iter_mut()) {
                        if !sample.is_finite() {
                            *sample = 0.0;
                        }
                    }
                }
                processor.process(left, right);
                guard.process(left, right);
            }
            Self::Signal {
                processor,
                inputs,
                outputs,
            } => {
                for _ in 0..left.len() {
                    outputs.fill(0.0);
                    processor.tick(inputs, outputs);
                    for (value, port) in outputs.iter_mut().zip(processor.outputs()) {
                        *value = port.kind.sanitize(*value);
                    }
                }
                left.fill(0.0);
                right.fill(0.0);
            }
        }
    }
}
