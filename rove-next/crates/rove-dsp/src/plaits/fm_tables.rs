// Copyright 2016, 2021 Emilie Gillet.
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
//! Original ratio and FIR values from pinned plaits/resources.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).

const RATIOS: [u32; 130] = [
    0xc140_0000,
    0xc140_0000,
    0xc140_0000,
    0xc13d_70a4,
    0xc13d_70a4,
    0xc13d_70a4,
    0xc131_c28f,
    0xc126_147b,
    0xc11a_6666,
    0xc10e_b852,
    0xc103_0a3d,
    0xc0ee_b852,
    0xc0d7_5c29,
    0xc0c0_0000,
    0xc0c0_0000,
    0xc0c0_0000,
    0xc0b1_74d5,
    0xc0a2_e9aa,
    0xc094_5e7e,
    0xc085_d353,
    0xc085_d353,
    0xc085_d353,
    0xc06a_31d1,
    0xc048_bcfd,
    0xc027_4828,
    0xc005_d353,
    0xbfc8_bcfd,
    0xbf85_d353,
    0xbf05_d353,
    0x0000_0000,
    0x0000_0000,
    0x0000_0000,
    0x3e23_d70a,
    0x3e23_d70a,
    0x3e23_d70a,
    0x3f63_d70a,
    0x3fcf_5c29,
    0x4016_6666,
    0x4045_1eb8,
    0x4073_d70a,
    0x4091_47ae,
    0x40a8_a3d7,
    0x40c0_0000,
    0x40c0_0000,
    0x40c0_0000,
    0x40ce_8b2b,
    0x40dd_1656,
    0x40eb_a182,
    0x40fa_2cad,
    0x40fa_2cad,
    0x40fa_2cad,
    0x4104_9188,
    0x410c_0cb9,
    0x4113_87eb,
    0x411b_031c,
    0x411b_031c,
    0x411b_031c,
    0x4124_4255,
    0x412d_818e,
    0x4136_c0c7,
    0x4140_0000,
    0x4140_0000,
    0x4140_0000,
    0x4142_8f5c,
    0x4142_8f5c,
    0x4142_8f5c,
    0x414a_138f,
    0x4151_97c2,
    0x4159_1bf5,
    0x4160_a027,
    0x4160_a027,
    0x4160_a027,
    0x416e_859c,
    0x417c_6b11,
    0x4185_2843,
    0x418c_1afe,
    0x418c_1afe,
    0x418c_1afe,
    0x4190_0000,
    0x4190_0000,
    0x4190_0000,
    0x4194_1405,
    0x4198_280a,
    0x4198_280a,
    0x4198_280a,
    0x419e_8b2b,
    0x419e_8b2b,
    0x419e_8b2b,
    0x41a5_4f98,
    0x41ac_1405,
    0x41ac_1405,
    0x41ac_1405,
    0x41b1_0f04,
    0x41b6_0a02,
    0x41bb_0501,
    0x41c0_0000,
    0x41c0_0000,
    0x41c0_0000,
    0x41c4_1405,
    0x41c8_280a,
    0x41c8_280a,
    0x41c8_280a,
    0x41cb_cad5,
    0x41cf_6d9f,
    0x41d3_106a,
    0x41d6_b335,
    0x41d6_b335,
    0x41d6_b335,
    0x41da_cd75,
    0x41de_e7b4,
    0x41de_e7b4,
    0x41de_e7b4,
    0x41e3_2dc7,
    0x41e7_73da,
    0x41eb_b9ed,
    0x41f0_0000,
    0x41f0_0000,
    0x41f0_0000,
    0x41f6_0000,
    0x41fc_0000,
    0x4201_0000,
    0x4204_0000,
    0x4207_0000,
    0x420a_0000,
    0x420d_0000,
    0x4210_0000,
    0x4210_0000,
    0x4210_0000,
    0x4210_0000,
    0x4210_0000,
];

pub(super) const FIR: [u32; 4] = [0x3cc8_1528, 0x3dbe_68b5, 0x3e2b_23f7, 0x3e5c_a50a];

/// Upstream normalized harmonics control, including its endpoint guard.
pub fn ratio_semitones(harmonics: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&harmonics) {
        return None;
    }
    let position = harmonics * 128.0;
    let i = position as usize;
    let a = f32::from_bits(*RATIOS.get(i)?);
    let b = f32::from_bits(*RATIOS.get(i + 1)?);
    Some(a + (b - a) * (position - i as f32))
}
