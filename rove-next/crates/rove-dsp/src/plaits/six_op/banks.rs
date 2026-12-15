//! ROVE starter banks, not the original Plaits DX7 ROM/third-party presets.
//! The existing strict MSFA codec owns DX-format validation.
use super::{
    core::is_modulator,
    voice::{Controls, Voice},
};
use crate::{
    msfa::{editor::{edit, Address}, factory, Error, Patch},
    plaits::{fm::valid, virtual_analog::Parameters},
    stmlib::Quantizer,
};

pub const PATCHES_PER_BANK: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    Bass,
    Keys,
    Texture,
}

impl Bank {
    /// Original parameter recipes based on ROVE's existing starter set.
    /// Each bank exercises all 32 routing algorithms; acoustic curation pending.
    pub fn patch(self, index: usize) -> Result<Patch, Error> {
        if index >= PATCHES_PER_BANK {
            return Err(Error::Parameter);
        }
        let (recipe, rate, sustain, mod_level, ratio) = match self {
            Self::Bass => (1, 96, 78, 70, 1),
            Self::Keys => (index % factory::COUNT, 94, 54, 74, 2),
            Self::Texture => (if index & 1 == 0 { 2 } else { 7 }, 43, 82, 61, 3),
        };
        let mut patch = factory::patch(recipe)?;
        let algorithm = index as u8;
        patch = edit(&patch, &[
            (Address::global("algorithm").ok_or(Error::Parameter)?, algorithm),
            (Address::global("feedback").ok_or(Error::Parameter)?, algorithm % 5),
        ])?;
        for i in 0..6 {
            let modulator = is_modulator(algorithm, i).ok_or(Error::Parameter)?;
            let field = |name| Address::operator(i, name).ok_or(Error::Parameter);
            patch = edit(&patch, &[
                (field("output")?, if modulator { mod_level + (i % 3) as u8 * 4 } else { 90 }),
                (field("coarse")?, if modulator { ratio + (i % 4) as u8 } else { 1 }),
                (field("rate1")?, rate),
                (field("level3")?, sustain),
                (field("level4")?, 0),
            ])?;
        }
        // Unique fixed-length names; no formatting/allocation on the audio thread.
        let prefix: &[u8; 6] = match self {
            Self::Bass => b"BASS  ",
            Self::Keys => b"KEYS  ",
            Self::Texture => b"TEXTUR",
        };
        let mut name = *b"          ";
        name.get_mut(..6).ok_or(Error::Length)?.copy_from_slice(prefix);
        let suffix = name.get_mut(6..8).ok_or(Error::Length)?;
        suffix.copy_from_slice(&[b'0' + (index / 10) as u8, b'0' + (index % 10) as u8]);
        let name = core::str::from_utf8(&name).map_err(|_| Error::Parameter)?;
        crate::msfa::editor::rename(&patch, name)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BankVoice {
    bank: Bank,
    rate: u32,
    select: Quantizer,
    voice: Option<Voice>,
    loaded: Option<u16>,
}

impl BankVoice {
    pub fn new(bank: Bank, rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            bank,
            rate,
            select: Quantizer::new(32, 0.005, false)?,
            voice: None,
            loaded: None,
        })
    }

    pub fn bank(&self) -> Bank {
        self.bank
    }

    pub fn selected(&self) -> Option<u16> {
        self.loaded
    }

    /// Patch selection is latched at note-on. Held notes keep their patches.
    /// MAIN and AUX are identical, as in the original SixOpEngine wrapper.
    pub fn render(
        &mut self,
        p: Parameters,
        gate: bool,
        strike: bool,
        velocity: f32,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p) || !(0.0..=1.0).contains(&velocity)
            || out.len() != aux.len() || out.is_empty() || out.len() > 128
        {
            return None;
        }
        let index = self.select.process(0, (p.harmonics * 1.02).min(1.0))?;
        if self.voice.is_none() || (strike && self.loaded != Some(index)) {
            let patch = self.bank.patch(usize::from(index)).ok()?;
            self.voice = Some(Voice::new(&patch, self.rate)?);
            self.loaded = Some(index);
        }
        self.voice.as_mut()?.render(Controls {
            note: p.note,
            velocity,
            brightness: p.timbre,
            envelope: p.morph,
            gate,
            sustain: false,
            strike,
        }, out)?;
        aux.copy_from_slice(out);
        Some(())
    }
}
