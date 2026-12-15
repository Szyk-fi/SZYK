//! Offline bulk FM editing. The shared Yamaha codec owns all field validation.
use crate::{fm_bank, fm_store};
use rove_audio::fm_instrument::{editor, sysex, FmPatch, BANK_BYTES};

pub const VOICES: usize = 32;

#[derive(Clone, Debug)]
pub struct Editor {
    channel: u8,
    patches: [FmPatch; VOICES],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voice {
    pub index: usize,
    pub name: String,
    pub algorithm: u8,
}

impl Editor {
    pub fn from_sysex(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != BANK_BYTES {
            return None;
        }
        let library = sysex::Library::parse(bytes).ok()?;
        if library.count() != VOICES {
            return None;
        }
        let mut patches = [library.voice(0)?; VOICES];
        for (i, dst) in patches.iter_mut().enumerate() {
            *dst = library.voice(i)?;
        }
        Some(Self {
            channel: *bytes.get(2)?,
            patches,
        })
    }

    pub fn from_asset(text: &str) -> Option<Self> {
        Self::from_sysex(&fm_bank::decode(text)?)
    }

    pub fn sysex(&self) -> Option<[u8; BANK_BYTES]> {
        sysex::encode_bank(&self.patches, self.channel).ok()
    }

    pub fn asset(&self) -> Option<String> {
        fm_bank::encode(&self.sysex()?)
    }

    pub fn voices(&self) -> impl Iterator<Item = Voice> + '_ {
        self.patches.iter().enumerate().map(|(index, patch)| Voice {
            index,
            name: fm_store::name(patch),
            algorithm: patch.bytes()[134],
        })
    }

    pub fn read(&self, index: usize, address: editor::Address) -> Option<u8> {
        address.read(self.patches.get(index)?)
    }

    pub fn edit(&mut self, index: usize, changes: &[(editor::Address, u8)]) -> Option<()> {
        let patch = self.patches.get_mut(index)?;
        let next = editor::edit(patch, changes).ok()?;
        *patch = next;
        Some(())
    }

    pub fn rename(&mut self, index: usize, name: &str) -> Option<()> {
        let patch = self.patches.get_mut(index)?;
        *patch = editor::rename(patch, name).ok()?;
        Some(())
    }

    pub fn copy(&mut self, from: usize, to: usize) -> Option<()> {
        let patch = *self.patches.get(from)?;
        *self.patches.get_mut(to)? = patch;
        Some(())
    }

    pub fn replace_single(&mut self, index: usize, bytes: &[u8]) -> Option<()> {
        let library = sysex::Library::parse(bytes).ok()?;
        if library.count() != 1 {
            return None;
        }
        *self.patches.get_mut(index)? = library.voice(0)?;
        Some(())
    }
}
