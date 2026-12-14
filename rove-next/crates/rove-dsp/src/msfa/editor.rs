//! Stable parameter identifiers for editing the MSFA voice format.
//! Every edit is validated transactionally using the lossless SysEx codec.
use super::{sysex, Error, Patch};

pub const OPERATOR_FIELDS: [&str; 21] = [
    "rate1",
    "rate2",
    "rate3",
    "rate4",
    "level1",
    "level2",
    "level3",
    "level4",
    "breakpoint",
    "left_depth",
    "right_depth",
    "left_curve",
    "right_curve",
    "rate_scaling",
    "ams",
    "velocity",
    "output",
    "mode",
    "coarse",
    "fine",
    "detune",
];

pub const GLOBAL_FIELDS: [&str; 19] = [
    "pitch_rate1",
    "pitch_rate2",
    "pitch_rate3",
    "pitch_rate4",
    "pitch_level1",
    "pitch_level2",
    "pitch_level3",
    "pitch_level4",
    "algorithm",
    "feedback",
    "osc_sync",
    "lfo_speed",
    "lfo_delay",
    "pitch_depth",
    "amplitude_depth",
    "lfo_sync",
    "lfo_wave",
    "pitch_sensitivity",
    "transpose",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    /// Packed order 0..5 means physical operator 6..1.
    Operator {
        index: usize,
        field: usize,
    },
    Global {
        field: usize,
    },
}

impl Address {
    pub fn operator(index: usize, name: &str) -> Option<Self> {
        if index >= 6 {
            return None;
        }
        let field = OPERATOR_FIELDS.iter().position(|&s| s == name)?;
        Some(Self::Operator { index, field })
    }

    pub fn global(name: &str) -> Option<Self> {
        let field = GLOBAL_FIELDS.iter().position(|&s| s == name)?;
        Some(Self::Global { field })
    }

    fn offset(self) -> Option<usize> {
        match self {
            Self::Operator { index, field } if index < 6 && field < 21 => Some(index * 21 + field),
            Self::Global { field } if field < 19 => Some(126 + field),
            _ => None,
        }
    }

    pub fn maximum(self) -> Option<u8> {
        self.offset()?;
        match self {
            Self::Operator { field, .. } => Some(match field {
                11 | 12 | 14 => 3,
                13 | 15 => 7,
                17 => 1,
                18 => 31,
                20 => 14,
                _ => 99,
            }),
            Self::Global { field } => Some(match field {
                8 => 31,
                9 | 17 => 7,
                10 | 15 => 1,
                16 => 5,
                18 => 48,
                _ => 99,
            }),
        }
    }

    pub fn read(self, patch: &Patch) -> Option<u8> {
        patch.bytes().get(self.offset()?).copied()
    }
}

/// Apply a bounded batch atomically. Duplicate addresses use the last edit.
pub fn edit(patch: &Patch, changes: &[(Address, u8)]) -> Result<Patch, Error> {
    if changes.len() > 145 {
        return Err(Error::Parameter);
    }
    let mut next = *patch;
    for &(address, value) in changes {
        if value > address.maximum().ok_or(Error::Parameter)? {
            return Err(Error::Parameter);
        }
        *next
            .0
            .get_mut(address.offset().ok_or(Error::Parameter)?)
            .ok_or(Error::Parameter)? = value;
    }
    sysex::pack(&next)?;
    Ok(next)
}

/// Assign a printable, space-padded name. Existing imported names are
/// otherwise preserved byte-for-byte; never silently truncate user text.
pub fn rename(patch: &Patch, name: &str) -> Result<Patch, Error> {
    if name.is_empty() || name.len() > 10 || !name.bytes().all(|b| (32..=126).contains(&b)) {
        return Err(Error::Parameter);
    }
    let mut next = *patch;
    let target = next.0.get_mut(145..155).ok_or(Error::Length)?;
    target.fill(b' ');
    for (dst, src) in target.iter_mut().zip(name.bytes()) {
        *dst = src;
    }
    sysex::pack(&next)?;
    Ok(next)
}
