//! Versioned cartridges: trusted builtins or bounded interpreted DSP programs.
use crate::{
    cartridge_ui::{self, Ui},
    preset::{self, PresetError},
    registry::{Registry, State},
};
use rove_sdk::app::valid_id;

pub const MAX_BYTES: usize = 65536;
pub const HOST_API: u32 = 1;
const MAGIC: &str = "ROVE-CARTRIDGE 1";
const MAGIC_UI: &str = "ROVE-CARTRIDGE 2";
const MAGIC_PROGRAM: &str = "ROVE-CARTRIDGE 3";
const MAGIC_BANK: &str = "ROVE-CARTRIDGE 4";
const MAGIC_FM_BANK: &str = "ROVE-CARTRIDGE 5";
const MAGIC_WORD: &str = "ROVE-CARTRIDGE 6";
const MAGIC_WAVE: &str = "ROVE-CARTRIDGE 7";
const MAGIC_PHRASE: &str = "ROVE-CARTRIDGE 8";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Synth,
    Envelope,
    Delay,
    Reverb,
}

impl Icon {
    pub fn parse(value: &str) -> Option<Self> {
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
    Ui(cartridge_ui::Error),
}

#[derive(Clone, Debug)]
pub struct Cartridge {
    id: String,
    release: u32,
    title: String,
    icon: Icon,
    defaults: State,
    ui: Option<Ui>,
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
        let sample = defaults.descriptor().id == crate::sample_app::ID;
        let fm = crate::fm_bank::supports(defaults.descriptor().id);
        let word = crate::speech_word::supports(defaults.descriptor().id);
        let wave = crate::wave_asset::Kind::for_engine(defaults.descriptor().id).is_some();
        if (sample && defaults.bank_source().is_none())
            || (defaults.bank_source().is_some() && !sample && !fm && !word && !wave)
        {
            return Err(Error::Format);
        }
        Ok(Self {
            id: id.to_owned(),
            release,
            title: title.to_owned(),
            icon,
            defaults,
            ui: None,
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

    pub fn ui(&self) -> Option<&Ui> {
        self.ui.as_ref()
    }

    pub fn with_ui(mut self, text: &str) -> Result<Self, Error> {
        let descriptor = self.defaults.descriptor();
        let ui = match crate::patch_app::used_controls(&self.defaults) {
            Some(used) => Ui::decode_showing(descriptor, &used, text),
            None => Ui::decode(descriptor, text),
        };
        self.ui = Some(ui.map_err(Error::Ui)?);
        if self.encode().len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        Ok(self)
    }

    pub fn encode(&self) -> String {
        let program = self.defaults.program_source().is_some();
        let bank = self.defaults.bank_source().is_some();
        let fm = bank && crate::fm_bank::supports(self.engine());
        let word = bank && crate::speech_word::supports(self.engine());
        let wave = bank && crate::wave_asset::Kind::for_engine(self.engine()).is_some();
        let phrase = word
            && self
                .defaults
                .bank_source()
                .is_some_and(crate::speech_word::is_phrase);
        let magic = if phrase {
            MAGIC_PHRASE
        } else if wave {
            MAGIC_WAVE
        } else if word {
            MAGIC_WORD
        } else if fm {
            MAGIC_FM_BANK
        } else if bank {
            MAGIC_BANK
        } else if program {
            MAGIC_PROGRAM
        } else if self.ui.is_some() {
            MAGIC_UI
        } else {
            MAGIC
        };
        let mode = if phrase {
            "speech-phrase"
        } else if wave {
            "wave-asset"
        } else if word {
            "speech-word"
        } else if fm {
            "fm-bank"
        } else if bank {
            "sample"
        } else if program {
            "program"
        } else {
            "builtin"
        };
        let mut text = format!(
            "{magic}\nid {}\nrelease {}\nhost {}\ntitle {}\nicon {}\nlayout both\nmode {mode}\n{}",
            self.id,
            self.release,
            HOST_API,
            self.title,
            self.icon.key(),
            preset::encode(&self.defaults)
        );
        if let Some(ui) = &self.ui {
            text.push_str("ui\n");
            text.push_str(&ui.encode());
        }
        text
    }

    pub fn decode(registry: &Registry, text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        let mut lines = text.splitn(9, '\n');
        let version = match lines.next() {
            Some(MAGIC) => 1,
            Some(MAGIC_UI) => 2,
            Some(MAGIC_PROGRAM) => 3,
            Some(MAGIC_BANK) => 4,
            Some(MAGIC_FM_BANK) => 5,
            Some(MAGIC_WORD) => 6,
            Some(MAGIC_WAVE) => 7,
            Some(MAGIC_PHRASE) => 8,
            _ => return Err(Error::Format),
        };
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
        let mode = match version {
            3 => "program",
            4 => "sample",
            5 => "fm-bank",
            6 => "speech-word",
            7 => "wave-asset",
            8 => "speech-phrase",
            _ => "builtin",
        };
        if field("layout ")? != "both" || field("mode ")? != mode {
            return Err(Error::Format);
        }
        let body = lines.next().ok_or(Error::Format)?;
        let (preset, ui) = match version {
            1 => (body, None),
            2 => {
                let (preset, ui) = body.split_once("\nui\n").ok_or(Error::Format)?;
                (preset, Some(ui))
            }
            _ => body
                .split_once("\nui\n")
                .map_or((body, None), |(preset, ui)| (preset, Some(ui))),
        };
        let defaults = preset::decode(registry, preset).map_err(Error::Preset)?;
        let has_bank = defaults.bank_source().is_some();
        let fm = crate::fm_bank::supports(defaults.descriptor().id);
        let word = crate::speech_word::supports(defaults.descriptor().id);
        let wave = crate::wave_asset::Kind::for_engine(defaults.descriptor().id).is_some();
        if defaults.program_source().is_some() != (version == 3)
            || has_bank != matches!(version, 4..=8)
            || (has_bank && fm != (version == 5))
            || (has_bank && word != matches!(version, 6 | 8))
            || (defaults
                .bank_source()
                .is_some_and(crate::speech_word::is_phrase)
                != (version == 8))
            || (has_bank && wave != (version == 7))
        {
            return Err(Error::Format);
        }
        let cartridge = Self::new(id, release, title, icon, defaults)?;
        if let Some(ui) = ui {
            cartridge.with_ui(ui)
        } else {
            Ok(cartridge)
        }
    }
}
