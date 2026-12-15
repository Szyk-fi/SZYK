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
        Self { factor, denominator }
    }

    pub fn valid(self) -> bool {
        (0.125..=8.0).contains(&self.factor) && (1..=109).contains(&self.denominator)
    }
}

pub const UNITY: Ratio = Ratio::new(1.0, 1);

pub const AUDIO: [[Ratio; 4]; 21] = [
    [Ratio::new(1.0, 1), Ratio::new(0.5, 2), Ratio::new(0.25, 4), Ratio::new(0.125, 8)],
    [Ratio::new(1.0, 1), Ratio::new(0.5, 2), Ratio::new(0.33333333, 3), Ratio::new(0.2, 5)],
    [Ratio::new(1.0, 1), Ratio::new(0.5, 2), Ratio::new(0.33333333, 3), Ratio::new(0.25, 4)],
    [Ratio::new(1.0, 1), Ratio::new(0.66666666, 3), Ratio::new(0.44444444, 9), Ratio::new(0.296296297, 27)],
    [Ratio::new(1.0, 1), Ratio::new(0.66666666, 3), Ratio::new(0.5, 2), Ratio::new(0.33333333, 3)],
    [Ratio::new(1.0, 1), Ratio::new(0.75, 4), Ratio::new(0.66666666, 3), Ratio::new(0.5, 2)],
    [Ratio::new(1.0, 1), Ratio::new(0.790123456, 81), Ratio::new(0.66666666, 3), Ratio::new(0.5, 2)],
    [Ratio::new(1.0, 1), Ratio::new(0.790123456, 81), Ratio::new(0.75, 4), Ratio::new(0.66666666, 3)],
    [Ratio::new(1.0, 1), Ratio::new(0.88888888, 9), Ratio::new(0.790123456, 81), Ratio::new(0.66666666, 3)],
    [Ratio::new(1.0, 1), Ratio::new(0.99090909091, 109), Ratio::new(0.987341772, 79), Ratio::new(0.9811320755, 53)],
    [Ratio::new(1.0, 1), Ratio::new(1.0, 1), Ratio::new(1.0, 1), Ratio::new(1.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(1.009174312, 109), Ratio::new(1.01265823, 79), Ratio::new(1.0188679245, 53)],
    [Ratio::new(1.0, 1), Ratio::new(1.125, 8), Ratio::new(1.265625, 64), Ratio::new(1.5, 2)],
    [Ratio::new(1.0, 1), Ratio::new(1.265625, 64), Ratio::new(1.3333333, 3), Ratio::new(1.5, 2)],
    [Ratio::new(1.0, 1), Ratio::new(1.265625, 64), Ratio::new(1.5, 2), Ratio::new(2.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(1.33333333, 3), Ratio::new(1.5, 2), Ratio::new(2.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(1.5, 2), Ratio::new(2.0, 1), Ratio::new(3.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(1.5, 2), Ratio::new(2.25, 4), Ratio::new(3.375, 8)],
    [Ratio::new(1.0, 1), Ratio::new(2.0, 1), Ratio::new(3.0, 1), Ratio::new(4.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(2.0, 1), Ratio::new(3.0, 1), Ratio::new(5.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(2.0, 1), Ratio::new(4.0, 1), Ratio::new(8.0, 1)],
];

pub const CONTROL: [[Ratio; 4]; 21] = [
    [Ratio::new(1.0, 1), Ratio::new(0.5, 2), Ratio::new(0.25, 4), Ratio::new(0.125, 8)],
    [Ratio::new(1.0, 1), Ratio::new(0.5, 2), Ratio::new(0.33333333, 3), Ratio::new(0.2, 5)],
    [Ratio::new(1.0, 1), Ratio::new(0.5, 2), Ratio::new(0.33333333, 3), Ratio::new(0.25, 4)],
    [Ratio::new(1.0, 1), Ratio::new(0.66666666, 3), Ratio::new(0.5, 2), Ratio::new(0.25, 4)],
    [Ratio::new(1.0, 1), Ratio::new(0.66666666, 3), Ratio::new(0.5, 2), Ratio::new(0.33333333, 3)],
    [Ratio::new(1.0, 1), Ratio::new(0.75, 4), Ratio::new(0.66666666, 3), Ratio::new(0.5, 2)],
    [Ratio::new(1.0, 1), Ratio::new(0.8, 5), Ratio::new(0.66666666, 3), Ratio::new(0.5, 2)],
    [Ratio::new(1.0, 1), Ratio::new(0.8, 5), Ratio::new(0.75, 3), Ratio::new(0.5, 2)],
    [Ratio::new(1.0, 1), Ratio::new(0.8, 5), Ratio::new(0.75, 4), Ratio::new(0.66666666, 3)],
    [Ratio::new(1.0, 1), Ratio::new(0.909090909091, 11), Ratio::new(0.857142857143, 7), Ratio::new(0.8, 5)],
    [Ratio::new(1.0, 1), Ratio::new(1.0, 1), Ratio::new(1.0, 1), Ratio::new(1.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(1.09090909091, 11), Ratio::new(1.142857143, 7), Ratio::new(1.2, 5)],
    [Ratio::new(1.0, 1), Ratio::new(1.25, 4), Ratio::new(1.33333333, 3), Ratio::new(1.5, 2)],
    [Ratio::new(1.0, 1), Ratio::new(1.25, 4), Ratio::new(1.33333333, 3), Ratio::new(2.0, 2)],
    [Ratio::new(1.0, 1), Ratio::new(1.25, 4), Ratio::new(1.5, 3), Ratio::new(2.0, 2)],
    [Ratio::new(1.0, 1), Ratio::new(1.33333333, 3), Ratio::new(1.5, 2), Ratio::new(2.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(1.5, 2), Ratio::new(2.0, 1), Ratio::new(3.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(1.5, 2), Ratio::new(2.0, 1), Ratio::new(4.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(2.0, 1), Ratio::new(3.0, 1), Ratio::new(4.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(2.0, 1), Ratio::new(3.0, 1), Ratio::new(5.0, 1)],
    [Ratio::new(1.0, 1), Ratio::new(2.0, 1), Ratio::new(4.0, 1), Ratio::new(8.0, 1)],
];
