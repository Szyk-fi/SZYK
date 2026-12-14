// Copyright 2013 Google Inc.
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Safe Rust adaptation of MSFA patch.cc UnpackPatch, with strict DX7
//! bulk-bank framing, checksum and parameter validation.
//! Source: google/music-synthesizer-for-android, f67d41d313b7dc85f6fb99e79e515cc9d208cfff.
//! This is an offline format decoder, not a complete FM voice.

pub mod editor;
pub mod envelope;
pub mod factory;
pub mod fm;
pub mod lfo;
pub mod poly;
pub mod sine;
pub mod sysex;
pub mod tables;
pub mod voice;

pub const PACKED_BYTES: usize = 128;
pub const PATCH_BYTES: usize = 156;
pub const BANK_VOICES: usize = 32;
pub const BANK_BYTES: usize = PACKED_BYTES * BANK_VOICES + 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Length,
    Framing,
    Checksum,
    Data,
    Parameter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patch([u8; PATCH_BYTES]);

impl Patch {
    pub fn bytes(&self) -> &[u8; PATCH_BYTES] {
        &self.0
    }

    pub fn operator(&self, packed_order: usize) -> Option<&[u8; 21]> {
        self.0.get(..126)?.as_chunks::<21>().0.get(packed_order)
    }

    pub fn name(&self) -> Option<&[u8; 10]> {
        self.0.get(145..155)?.try_into().ok()
    }
}

fn operator(src: &[u8; 17]) -> Result<[u8; 21], Error> {
    let [r1, r2, r3, r4, l1, l2, l3, l4, bp, ld, rd, curves, detune_rs, kvs_ams, level, coarse_mode, fine] =
        *src;
    if [r1, r2, r3, r4, l1, l2, l3, l4, bp, ld, rd, level, fine]
        .iter()
        .any(|&v| v > 99)
        || curves > 15
        || detune_rs >> 3 > 14
        || kvs_ams > 31
        || coarse_mode > 63
    {
        return Err(Error::Parameter);
    }
    Ok([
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
        curves & 3,
        (curves >> 2) & 3,
        detune_rs & 7,
        kvs_ams & 3,
        kvs_ams >> 2,
        level,
        coarse_mode & 1,
        coarse_mode >> 1,
        fine,
        detune_rs >> 3,
    ])
}

fn common(src: &[u8; 26]) -> Result<[u8; 30], Error> {
    let [r1, r2, r3, r4, l1, l2, l3, l4, algorithm, sync_fb, speed, delay, pmd, amd, lfo, transpose, n0, n1, n2, n3, n4, n5, n6, n7, n8, n9] =
        *src;
    let wave = (lfo >> 1) & 7;
    if [r1, r2, r3, r4, l1, l2, l3, l4, speed, delay, pmd, amd]
        .iter()
        .any(|&v| v > 99)
        || algorithm > 31
        || sync_fb > 15
        || wave > 5
        || transpose > 48
    {
        return Err(Error::Parameter);
    }
    Ok([
        r1,
        r2,
        r3,
        r4,
        l1,
        l2,
        l3,
        l4,
        algorithm,
        sync_fb & 7,
        sync_fb >> 3,
        speed,
        delay,
        pmd,
        amd,
        lfo & 1,
        wave,
        lfo >> 4,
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
        0x3f,
    ])
}

/// Preserve the upstream bulk operator order (operator 6 first).
/// Reject malformed/reserved field values instead of clamping silently.
pub fn unpack(src: &[u8; PACKED_BYTES]) -> Result<Patch, Error> {
    if src.iter().any(|&v| v > 127) {
        return Err(Error::Data);
    }
    let (ops, global) = src.split_at(102);
    let mut result = [0; PATCH_BYTES];
    let (out_ops, out_global) = result.split_at_mut(126);
    for (input, output) in ops
        .as_chunks::<17>()
        .0
        .iter()
        .zip(out_ops.as_chunks_mut::<21>().0)
    {
        *output = operator(input)?;
    }
    let global: &[u8; 26] = global.try_into().map_err(|_| Error::Length)?;
    out_global.copy_from_slice(&common(global)?);
    Ok(Patch(result))
}

/// A validated 32-voice Yamaha-format bulk SysEx message. Borrows the
/// original buffer; no allocations or interpretation of external files.
pub struct Bank<'a> {
    channel: u8,
    data: &'a [u8],
}

impl<'a> Bank<'a> {
    pub fn parse(packet: &'a [u8]) -> Result<Self, Error> {
        if packet.len() != BANK_BYTES {
            return Err(Error::Length);
        }
        let (header, rest) = packet.split_at(6);
        let [0xf0, 0x43, channel, 0x09, 0x20, 0x00] = header else {
            return Err(Error::Framing);
        };
        if *channel > 15 {
            return Err(Error::Framing);
        }
        let (data, trailer) = rest.split_at(BANK_VOICES * PACKED_BYTES);
        let [checksum, 0xf7] = trailer else {
            return Err(Error::Framing);
        };
        if *checksum > 127 || data.iter().any(|&v| v > 127) {
            return Err(Error::Data);
        }
        let sum: u32 = data.iter().map(|&v| u32::from(v)).sum();
        if (sum + u32::from(*checksum)) & 127 != 0 {
            return Err(Error::Checksum);
        }
        for voice in data.as_chunks::<PACKED_BYTES>().0 {
            unpack(voice)?;
        }
        Ok(Self {
            channel: *channel,
            data,
        })
    }

    pub fn channel(&self) -> u8 {
        self.channel
    }

    pub fn voice(&self, index: usize) -> Option<Patch> {
        unpack(self.data.as_chunks::<PACKED_BYTES>().0.get(index)?).ok()
    }
}
