//! Immutable assets prepared on the control plane, never decoded in callbacks.
use super::{engine::Engine, Instrument, Model};
use rove_dsp::{
    msfa::{Bank as DxBank, BANK_BYTES},
    plaits::speech::word::Word,
};

pub(super) enum Asset {
    Fm(Box<[u8; BANK_BYTES]>),
    Word(Box<Word>),
}

impl Asset {
    pub(super) fn apply(&self, engine: &mut Engine) -> Option<()> {
        match self {
            Self::Fm(bank) => engine.import_fm_bank(bank.as_slice()),
            Self::Word(word) => engine.import_speech_word(**word),
        }
    }

    pub(super) fn reservation(model: Model) -> usize {
        if Instrument::accepts_fm_bank(model) {
            BANK_BYTES
        } else if model == Model::Speech {
            core::mem::size_of::<Word>()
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

    pub fn valid_speech_word(packet: &[u8]) -> bool {
        Word::decode(packet).is_ok()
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
