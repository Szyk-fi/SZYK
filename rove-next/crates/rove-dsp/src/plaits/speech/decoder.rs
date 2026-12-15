// Copyright 2016 Emilie Gillet.
//
// Author: Emilie Gillet (emilie.o.gillet@gmail.com)
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.
//
//! Bounded LPC10 word decoding from caller-owned packed bytes.
//! Original bit order and coefficient tables, with explicit capacity checks.
use super::lpc::Frame;

const ENERGY: [i16; 16] = [0, 2, 3, 4, 5, 7, 10, 15, 20, 32, 41, 57, 81, 114, 161, 255];
const PERIOD: [i16; 64] = [
    0, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38,
    39, 40, 41, 42, 43, 45, 47, 49, 51, 53, 54, 57, 59, 61, 63, 66, 69, 71, 73, 77, 79, 81, 85, 87,
    92, 95, 99, 102, 106, 110, 115, 119, 123, 128, 133, 138, 143, 149, 154, 160,
];
const K0: [i16; 32] = [
    -32064, -31872, -31808, -31680, -31552, -31424, -31232, -30848, -30592, -30336, -30016, -29696,
    -29376, -28928, -28480, -27968, -26368, -24256, -21632, -18368, -14528, -10048, -5184, 0, 5184,
    10048, 14528, 18368, 21632, 24256, 26368, 27968,
];
const K1: [i16; 32] = [
    -20992, -19328, -17536, -15552, -13440, -11200, -8768, -6272, -3712, -1088, 1536, 4160, 6720,
    9216, 11584, 13824, 15936, 17856, 19648, 21248, 22656, 24000, 25152, 26176, 27072, 27840,
    28544, 29120, 29632, 30080, 30464, 32384,
];
const K2: [i16; 16] = [
    -110, -97, -83, -70, -56, -43, -29, -16, -2, 11, 25, 38, 52, 65, 79, 92,
];
const K3: [i16; 16] = [
    -82, -68, -54, -40, -26, -12, 1, 15, 29, 43, 57, 71, 85, 99, 113, 126,
];
const K4: [i16; 16] = [
    -82, -70, -59, -47, -35, -24, -12, -1, 11, 23, 34, 46, 57, 69, 81, 92,
];
const K5: [i16; 16] = [
    -64, -53, -42, -31, -20, -9, 3, 14, 25, 36, 47, 58, 69, 80, 91, 102,
];
const K6: [i16; 16] = [
    -77, -65, -53, -41, -29, -17, -5, 7, 19, 31, 43, 55, 67, 79, 90, 102,
];
const K7: [i16; 8] = [-64, -40, -16, 7, 31, 55, 79, 102];
const K8: [i16; 8] = [-64, -44, -24, -4, 16, 37, 57, 77];
const K9: [i16; 8] = [-51, -33, -15, 4, 22, 32, 59, 77];

const COEFFICIENTS: [&[i16]; 10] = [&K0, &K1, &K2, &K3, &K4, &K5, &K6, &K7, &K8, &K9];
const WIDTHS: [usize; 10] = [5, 5, 4, 4, 4, 4, 4, 3, 3, 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Truncated,
    Capacity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub frames: usize,
    pub bytes: usize,
}

struct Bits<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl Bits<'_> {
    fn read(&mut self, width: usize) -> Result<usize, Error> {
        let mut result = 0;
        for _ in 0..width {
            let byte = *self.bytes.get(self.offset / 8).ok_or(Error::Truncated)?;
            result = (result << 1) | usize::from((byte >> (self.offset % 8)) & 1);
            self.offset += 1;
        }
        Ok(result)
    }
}

/// Decode one word through its end marker, returning the next byte boundary.
/// On error the caller must discard any partially written output frames.
pub fn decode_word(data: &[u8], output: &mut [Frame]) -> Result<Decoded, Error> {
    let mut bits = Bits {
        bytes: data,
        offset: 0,
    };
    let mut frame = Frame::default();
    let mut count = 0;
    loop {
        let energy = bits.read(4)?;
        if energy == 15 {
            return Ok(Decoded {
                frames: count,
                bytes: bits.offset.div_ceil(8),
            });
        }
        let target = output.get_mut(count).ok_or(Error::Capacity)?;
        frame.energy = *ENERGY.get(energy).ok_or(Error::Truncated)? as u8;
        if energy != 0 {
            let repeat = bits.read(1)? != 0;
            frame.period = *PERIOD.get(bits.read(6)?).ok_or(Error::Truncated)? as u8;
            if !repeat {
                let active = if frame.period == 0 { 4 } else { 10 };
                for (i, ((coefficient, table), width)) in frame
                    .coefficients
                    .iter_mut()
                    .zip(COEFFICIENTS)
                    .zip(WIDTHS)
                    .take(active)
                    .enumerate()
                {
                    let value = *table.get(bits.read(width)?).ok_or(Error::Truncated)?;
                    *coefficient = if i < 2 { value } else { value * 256 };
                }
            }
        }
        *target = frame;
        count += 1;
    }
}
