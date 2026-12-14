//! Versioned data-only cartridges. No package-supplied executable code is loaded.
use crate::{
    preset::{self, PresetError},
    registry::{Registry, State},
};
use rove_sdk::app::valid_id;

pub const MAX_BYTES: usize = 65536;
pub const HOST_API: u32 = 1;
const MAGIC: &str = "ROVE-CARTRIDGE 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Synth,
    Envelope,
    Delay,
    Reverb,
}

impl Icon {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "synth" => Some(Self::Synth),
            "envelope" => Some(Self::Envelope),
            "delay" => Some(Self::Delay),
            "reverb" => Some(Self::Reverb),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Synth => "synth",
            Self::Envelope => "envelope",
            Self::Delay => "delay",
            Self::Reverb => "reverb",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Format,
    TooLarge,
    IncompatibleHost,
    InvalidIdentity,
    Preset(PresetError),
}

#[derive(Clone, Debug)]
pub struct Cartridge {
    id: String,
    release: u32,
    title: String,
    icon: Icon,
    defaults: State,
}

impl Cartridge {
    pub fn new(
        id: &str,
        release: u32,
        title: &str,
        icon: Icon,
        defaults: State,
    ) -> Result<Self, Error> {
        if !valid_id(id)
            || release == 0
            || title.is_empty()
            || title.len() > 80
            || title.trim() != title
            || title.chars().any(|c| c.is_control())
        {
            return Err(Error::InvalidIdentity);
        }
        Ok(Self {
            id: id.to_owned(),
            release,
            title: title.to_owned(),
            icon,
            defaults,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn release(&self) -> u32 {
        self.release
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn icon(&self) -> Icon {
        self.icon
    }

    pub fn engine(&self) -> &'static str {
        self.defaults.descriptor().id
    }

    /// Every launch starts with independently owned defaults.
    pub fn launch(&self) -> State {
        self.defaults.clone()
    }

    pub fn encode(&self) -> String {
        format!(
            "{MAGIC}\nid {}\nrelease {}\nhost {}\ntitle {}\nicon {}\nlayout both\nmode builtin\n{}",
            self.id,
            self.release,
            HOST_API,
            self.title,
            self.icon.key(),
            preset::encode(&self.defaults)
        )
    }

    pub fn decode(registry: &Registry, text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        let mut lines = text.splitn(9, '\n');
        if lines.next() != Some(MAGIC) {
            return Err(Error::Format);
        }
        let mut field = |key| {
            lines
                .next()
                .and_then(|line| line.strip_prefix(key))
                .ok_or(Error::Format)
        };
        let id = field("id ")?;
        let release = field("release ")?.parse().map_err(|_| Error::Format)?;
        let host: u32 = field("host ")?.parse().map_err(|_| Error::Format)?;
        if host != HOST_API {
            return Err(Error::IncompatibleHost);
        }
        let title = field("title ")?;
        let icon = Icon::parse(field("icon ")?).ok_or(Error::Format)?;
        if field("layout ")? != "both" || field("mode ")? != "builtin" {
            return Err(Error::Format);
        }
        let defaults = preset::decode(registry, lines.next().ok_or(Error::Format)?)
            .map_err(Error::Preset)?;
        Self::new(id, release, title, icon, defaults)
    }
}
