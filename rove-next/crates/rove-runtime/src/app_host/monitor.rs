//! Independent mixer monitoring for persistent stereo cables.
use super::{Error, Host, Id};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hear {
    #[default]
    Processed,
    Dry,
    Both,
}

impl Hear {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "processed" => Some(Self::Processed),
            "dry" => Some(Self::Dry),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Processed => "processed",
            Self::Dry => "dry",
            Self::Both => "both",
        }
    }

    pub(super) fn mix(self, processed: f32, dry: f32) -> f32 {
        match self {
            Self::Processed => processed,
            Self::Dry => dry,
            Self::Both => processed + dry,
        }
    }
}

impl Host {
    pub fn monitor(&mut self, id: Id, direct: bool, hear: Hear) -> Result<(), Error> {
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if i.state.signal_ports().is_some()
            || (hear != Hear::Processed && !i.state.descriptor().audio_input)
        {
            return Err(Error::InvalidControl);
        }
        i.direct = direct;
        i.hear = hear;
        Ok(())
    }

    /// All audio strips, including suspended ones, retain their monitoring.
    pub fn monitors(&self) -> impl Iterator<Item = (Id, bool, Hear)> + '_ {
        self.instances
            .iter()
            .filter(|(_, i)| i.state.signal_ports().is_none())
            .map(|(&id, i)| (id, i.direct, i.hear))
    }
}
