//! Validated Yamaha DX7 single-voice and bulk-bank interchange.
//! The existing unpacked MSFA layout has one extra operator-enable byte;
//! standard Yamaha SysEx cannot represent that byte. Reject lossy export.
use super::{unpack, Bank, Error, Patch, BANK_BYTES, BANK_VOICES, PACKED_BYTES};

pub const SINGLE_BYTES: usize = 163;

fn checksum(data: &[u8]) -> u8 {
    let sum: u32 = data.iter().map(|&v| u32::from(v)).sum();
    ((128 - (sum & 127)) & 127) as u8
}

pub fn pack(patch: &Patch) -> Result<[u8; PACKED_BYTES], Error> {
    let mut bytes = [0; PACKED_BYTES];
    let (ops, global) = bytes.split_at_mut(102);
    for (i, dst) in ops.as_chunks_mut::<17>().0.iter_mut().enumerate() {
        let &[r1, r2, r3, r4, l1, l2, l3, l4, bp, ld, rd, lc, rc, rs, ams, kvs, level, mode, coarse, fine, detune] =
            patch.operator(i).ok_or(Error::Parameter)?;
        if lc > 3
            || rc > 3
            || rs > 7
            || ams > 3
            || kvs > 7
            || mode > 1
            || coarse > 31
            || detune > 14
        {
            return Err(Error::Parameter);
        }
        *dst = [
            r1,
            r2,
            r3,
            r4,
            l1,
            l2,
            l3,
            l4,
            bp,
            ld,
            rd,
            lc | (rc << 2),
            rs | (detune << 3),
            ams | (kvs << 2),
            level,
            mode | (coarse << 1),
            fine,
        ];
    }
    let &[r1, r2, r3, r4, l1, l2, l3, l4, alg, fb, sync, speed, delay, pmd, amd, lks, wave, pms, transpose, n0, n1, n2, n3, n4, n5, n6, n7, n8, n9, mask] =
        patch.bytes().get(126..).ok_or(Error::Length)?
    else {
        return Err(Error::Length);
    };
    if fb > 7 || sync > 1 || lks > 1 || wave > 5 || pms > 7 || mask != 0x3f {
        return Err(Error::Parameter);
    }
    global.copy_from_slice(&[
        r1,
        r2,
        r3,
        r4,
        l1,
        l2,
        l3,
        l4,
        alg,
        fb | (sync << 3),
        speed,
        delay,
        pmd,
        amd,
        lks | (wave << 1) | (pms << 4),
        transpose,
        n0,
        n1,
        n2,
        n3,
        n4,
        n5,
        n6,
        n7,
        n8,
        n9,
    ]);
    if unpack(&bytes)? != *patch {
        return Err(Error::Parameter);
    }
    Ok(bytes)
}

pub fn decode_single(packet: &[u8]) -> Result<Patch, Error> {
    if packet.len() != SINGLE_BYTES {
        return Err(Error::Length);
    }
    let (header, rest) = packet.split_at(6);
    let [0xf0, 0x43, channel, 0, 1, 0x1b] = header else {
        return Err(Error::Framing);
    };
    if *channel > 15 {
        return Err(Error::Framing);
    }
    let (data, trailer) = rest.split_at(155);
    let [sum, 0xf7] = trailer else {
        return Err(Error::Framing);
    };
    if *sum > 127 || data.iter().any(|&v| v > 127) {
        return Err(Error::Data);
    }
    if checksum(data) != *sum {
        return Err(Error::Checksum);
    }
    let mut expanded = [0x3f; super::PATCH_BYTES];
    let (target, _) = expanded.split_at_mut(155);
    target.copy_from_slice(data);
    let patch = Patch(expanded);
    pack(&patch)?;
    Ok(patch)
}

pub fn encode_single(patch: &Patch, channel: u8) -> Result<[u8; SINGLE_BYTES], Error> {
    if channel > 15 {
        return Err(Error::Framing);
    }
    pack(patch)?;
    let mut packet = [0; SINGLE_BYTES];
    let (header, rest) = packet.split_at_mut(6);
    header.copy_from_slice(&[0xf0, 0x43, channel, 0, 1, 0x1b]);
    let (data, trailer) = rest.split_at_mut(155);
    data.copy_from_slice(patch.bytes().get(..155).ok_or(Error::Length)?);
    trailer.copy_from_slice(&[checksum(data), 0xf7]);
    Ok(packet)
}

pub fn encode_bank(patches: &[Patch; BANK_VOICES], channel: u8) -> Result<[u8; BANK_BYTES], Error> {
    if channel > 15 {
        return Err(Error::Framing);
    }
    let mut packet = [0; BANK_BYTES];
    let (header, rest) = packet.split_at_mut(6);
    header.copy_from_slice(&[0xf0, 0x43, channel, 9, 0x20, 0]);
    let (data, trailer) = rest.split_at_mut(BANK_VOICES * PACKED_BYTES);
    for (dst, patch) in data
        .as_chunks_mut::<PACKED_BYTES>()
        .0
        .iter_mut()
        .zip(patches)
    {
        *dst = pack(patch)?;
    }
    trailer.copy_from_slice(&[checksum(data), 0xf7]);
    Ok(packet)
}

/// Borrowed, fully validated single voice or bulk bank. No file IO.
pub enum Library<'a> {
    Single(Patch),
    Bank(Bank<'a>),
}

impl<'a> Library<'a> {
    pub fn parse(packet: &'a [u8]) -> Result<Self, Error> {
        match packet.len() {
            SINGLE_BYTES => decode_single(packet).map(Self::Single),
            BANK_BYTES => Bank::parse(packet).map(Self::Bank),
            _ => Err(Error::Length),
        }
    }

    pub fn count(&self) -> usize {
        match self {
            Self::Single(_) => 1,
            Self::Bank(_) => BANK_VOICES,
        }
    }

    pub fn voice(&self, index: usize) -> Option<Patch> {
        match self {
            Self::Single(patch) => (index == 0).then_some(*patch),
            Self::Bank(bank) => bank.voice(index),
        }
    }
}
