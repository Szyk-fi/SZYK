//! Immutable assets prepared on the control plane, never decoded in callbacks.
use super::{engine::Engine, Instrument, Model};
use rove_dsp::{
    msfa::{Bank as DxBank, BANK_BYTES},
    plaits::{
        speech::word::Word,
        wave_terrain::USER_TERRAIN_SIZE,
        wavetable_user::{Bank as WaveBank, BYTES as WAVETABLE_BYTES},
    },
};
use std::sync::Arc;

pub(super) enum Asset {
    Fm(Box<[u8; BANK_BYTES]>),
    Word(Box<Word>),
    Wavetable(Arc<WaveBank>),
    Terrain(Arc<[i8; USER_TERRAIN_SIZE]>),
}

impl Asset {
    pub(super) fn apply(&self, engine: &mut Engine) -> Option<()> {
        match self {
            Self::Fm(bank) => engine.import_fm_bank(bank.as_slice()),
            Self::Word(word) => engine.import_speech_word(**word),
            Self::Wavetable(bank) => engine.import_wavetable(bank),
            Self::Terrain(terrain) => engine.import_terrain(terrain),
        }
    }

    pub(super) fn reservation(model: Model) -> usize {
        if Instrument::accepts_fm_bank(model) {
            BANK_BYTES
        } else if model == Model::Speech {
            core::mem::size_of::<Word>()
        } else if model == Model::Wavetable {
            core::mem::size_of::<WaveBank>()
        } else if model == Model::WaveTerrain {
            USER_TERRAIN_SIZE
        } else {
            0
        }
    }
}

impl Instrument {
    pub fn accepts_fm_bank(model: Model) -> bool {
        matches!(
            model,
            Model::SixOpBass | Model::SixOpKeys | Model::SixOpTexture
        )
    }

    pub fn valid_fm_bank(packet: &[u8]) -> bool {
        DxBank::parse(packet).is_ok()
    }

    pub fn set_fm_bank(&mut self, packet: &[u8]) -> bool {
        if self.rate != 0 || !Self::accepts_fm_bank(self.model)
            || !Self::valid_fm_bank(packet)
        {
            return false;
        }
        let Ok(bytes) = <&[u8; BANK_BYTES]>::try_from(packet) else {
            return false;
        };
        self.asset = Some(Asset::Fm(Box::new(*bytes)));
        true
    }

    pub fn valid_wavetable(packet: &[u8]) -> bool {
        packet.len() == WAVETABLE_BYTES
    }

    pub fn valid_terrain(packet: &[u8]) -> bool {
        packet.len() == USER_TERRAIN_SIZE
    }

    pub fn set_wavetable(&mut self, packet: &[u8]) -> bool {
        if self.rate != 0 || self.model != Model::Wavetable {
            return false;
        }
        let Some(bank) = WaveBank::from_pcm(packet) else {
            return false;
        };
        self.asset = Some(Asset::Wavetable(Arc::new(bank)));
        true
    }

    pub fn set_terrain(&mut self, packet: &[u8]) -> bool {
        if self.rate != 0 || self.model != Model::WaveTerrain {
            return false;
        }
        let Ok(bytes) = <&[u8; USER_TERRAIN_SIZE]>::try_from(packet) else {
            return false;
        };
        self.asset = Some(Asset::Terrain(Arc::new(bytes.map(|v| v as i8))));
        true
    }

    pub fn valid_speech_word(packet: &[u8]) -> bool {
        Word::decode(packet).is_ok()
    }

    pub fn valid_speech_phrase(packet: &[u8]) -> bool {
        Word::decode_phrase(packet).is_ok()
    }

    /// The phrase occupies the same bounded prepared frame storage as a word.
    pub fn set_speech_phrase(&mut self, packet: &[u8]) -> bool {
        if self.rate != 0 || self.model != Model::Speech {
            return false;
        }
        let Ok(word) = Word::decode_phrase(packet) else {
            return false;
        };
        self.asset = Some(Asset::Word(Box::new(word)));
        true
    }

    /// Install a word only on an unprepared speech instance.
    pub fn set_speech_word(&mut self, packet: &[u8]) -> bool {
        if self.rate != 0 || self.model != Model::Speech {
            return false;
        }
        let Ok(word) = Word::decode(packet) else {
            return false;
        };
        self.asset = Some(Asset::Word(Box::new(word)));
        true
    }
}
