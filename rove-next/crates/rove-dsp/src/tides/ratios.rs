// Copyright 2017 Emilie Gillet.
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
// See http://creativecommons.org/licenses/MIT/ for more information.
//

//! Pinned Tides 2 ratio tables, adapted to immutable Rust values.
//! Source: eurorack f4cfa7697095a28d292bff758beb51deb49b5a86,
//! tides2/poly_slope_generator.cc.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ratio {
    pub factor: f32,
    pub denominator: u16,
}

impl Ratio {
    pub const fn new(factor: f32, denominator: u16) -> Self {
        Self {
            factor,
            denominator,
        }
    }

    pub fn valid(self) -> bool {
        (0.125..=8.0).contains(&self.factor) && (1..=109).contains(&self.denominator)
    }
}

pub const UNITY: Ratio = Ratio::new(f32::from_bits(0x3f800000), 1);

pub const AUDIO: [[Ratio; 4]; 21] = [
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f000000), 2),
        Ratio::new(f32::from_bits(0x3e800000), 4),
        Ratio::new(f32::from_bits(0x3e000000), 8),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f000000), 2),
        Ratio::new(f32::from_bits(0x3eaaaaab), 3),
        Ratio::new(f32::from_bits(0x3e4ccccd), 5),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f000000), 2),
        Ratio::new(f32::from_bits(0x3eaaaaab), 3),
        Ratio::new(f32::from_bits(0x3e800000), 4),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
        Ratio::new(f32::from_bits(0x3ee38e39), 9),
        Ratio::new(f32::from_bits(0x3e97b426), 27),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
        Ratio::new(f32::from_bits(0x3f000000), 2),
        Ratio::new(f32::from_bits(0x3eaaaaab), 3),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f400000), 4),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
        Ratio::new(f32::from_bits(0x3f000000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f4a4588), 81),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
        Ratio::new(f32::from_bits(0x3f000000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f4a4588), 81),
        Ratio::new(f32::from_bits(0x3f400000), 4),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f638e39), 9),
        Ratio::new(f32::from_bits(0x3f4a4588), 81),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f7dac38), 109),
        Ratio::new(f32::from_bits(0x3f7cc26e), 79),
        Ratio::new(f32::from_bits(0x3f7b2b79), 53),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f800000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f812ca0), 109),
        Ratio::new(f32::from_bits(0x3f819ec9), 79),
        Ratio::new(f32::from_bits(0x3f826a44), 53),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f900000), 8),
        Ratio::new(f32::from_bits(0x3fa20000), 64),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3fa20000), 64),
        Ratio::new(f32::from_bits(0x3faaaaaa), 3),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3fa20000), 64),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
        Ratio::new(f32::from_bits(0x40000000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3faaaaab), 3),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
        Ratio::new(f32::from_bits(0x40000000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
        Ratio::new(f32::from_bits(0x40000000), 1),
        Ratio::new(f32::from_bits(0x40400000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
        Ratio::new(f32::from_bits(0x40100000), 4),
        Ratio::new(f32::from_bits(0x40580000), 8),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x40000000), 1),
        Ratio::new(f32::from_bits(0x40400000), 1),
        Ratio::new(f32::from_bits(0x40800000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x40000000), 1),
        Ratio::new(f32::from_bits(0x40400000), 1),
        Ratio::new(f32::from_bits(0x40a00000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x40000000), 1),
        Ratio::new(f32::from_bits(0x40800000), 1),
        Ratio::new(f32::from_bits(0x41000000), 1),
    ],
];

pub const CONTROL: [[Ratio; 4]; 21] = [
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f000000), 2),
        Ratio::new(f32::from_bits(0x3e800000), 4),
        Ratio::new(f32::from_bits(0x3e000000), 8),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f000000), 2),
        Ratio::new(f32::from_bits(0x3eaaaaab), 3),
        Ratio::new(f32::from_bits(0x3e4ccccd), 5),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f000000), 2),
        Ratio::new(f32::from_bits(0x3eaaaaab), 3),
        Ratio::new(f32::from_bits(0x3e800000), 4),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
        Ratio::new(f32::from_bits(0x3f000000), 2),
        Ratio::new(f32::from_bits(0x3e800000), 4),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
        Ratio::new(f32::from_bits(0x3f000000), 2),
        Ratio::new(f32::from_bits(0x3eaaaaab), 3),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f400000), 4),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
        Ratio::new(f32::from_bits(0x3f000000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f4ccccd), 5),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
        Ratio::new(f32::from_bits(0x3f000000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f4ccccd), 5),
        Ratio::new(f32::from_bits(0x3f400000), 3),
        Ratio::new(f32::from_bits(0x3f000000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f4ccccd), 5),
        Ratio::new(f32::from_bits(0x3f400000), 4),
        Ratio::new(f32::from_bits(0x3f2aaaab), 3),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f68ba2f), 11),
        Ratio::new(f32::from_bits(0x3f5b6db7), 7),
        Ratio::new(f32::from_bits(0x3f4ccccd), 5),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f800000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3f8ba2e9), 11),
        Ratio::new(f32::from_bits(0x3f924925), 7),
        Ratio::new(f32::from_bits(0x3f99999a), 5),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3fa00000), 4),
        Ratio::new(f32::from_bits(0x3faaaaab), 3),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3fa00000), 4),
        Ratio::new(f32::from_bits(0x3faaaaab), 3),
        Ratio::new(f32::from_bits(0x40000000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3fa00000), 4),
        Ratio::new(f32::from_bits(0x3fc00000), 3),
        Ratio::new(f32::from_bits(0x40000000), 2),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3faaaaab), 3),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
        Ratio::new(f32::from_bits(0x40000000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
        Ratio::new(f32::from_bits(0x40000000), 1),
        Ratio::new(f32::from_bits(0x40400000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x3fc00000), 2),
        Ratio::new(f32::from_bits(0x40000000), 1),
        Ratio::new(f32::from_bits(0x40800000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x40000000), 1),
        Ratio::new(f32::from_bits(0x40400000), 1),
        Ratio::new(f32::from_bits(0x40800000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x40000000), 1),
        Ratio::new(f32::from_bits(0x40400000), 1),
        Ratio::new(f32::from_bits(0x40a00000), 1),
    ],
    [
        Ratio::new(f32::from_bits(0x3f800000), 1),
        Ratio::new(f32::from_bits(0x40000000), 1),
        Ratio::new(f32::from_bits(0x40800000), 1),
        Ratio::new(f32::from_bits(0x41000000), 1),
    ],
];
