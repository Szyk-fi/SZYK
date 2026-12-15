// Copyright 2014 Emilie Gillet.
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
//! Clouds source grain size lookup (32 kHz units).
const SIZE: [u16; 257] = [
    1024, 1035, 1046, 1057, 1069, 1080, 1092, 1104, 1116, 1128,
    1141, 1153, 1166, 1178, 1191, 1204, 1217, 1231, 1244, 1257,
    1271, 1285, 1299, 1313, 1327, 1342, 1357, 1371, 1386, 1401,
    1417, 1432, 1448, 1463, 1479, 1495, 1512, 1528, 1545, 1562,
    1579, 1596, 1613, 1631, 1649, 1667, 1685, 1703, 1722, 1740,
    1759, 1779, 1798, 1817, 1837, 1857, 1878, 1898, 1919, 1940,
    1961, 1982, 2004, 2025, 2048, 2070, 2092, 2115, 2138, 2161,
    2185, 2209, 2233, 2257, 2282, 2307, 2332, 2357, 2383, 2409,
    2435, 2462, 2488, 2515, 2543, 2571, 2599, 2627, 2655, 2684,
    2714, 2743, 2773, 2803, 2834, 2865, 2896, 2927, 2959, 2991,
    3024, 3057, 3090, 3124, 3158, 3192, 3227, 3262, 3298, 3334,
    3370, 3407, 3444, 3481, 3519, 3558, 3596, 3635, 3675, 3715,
    3756, 3796, 3838, 3880, 3922, 3965, 4008, 4051, 4096, 4140,
    4185, 4231, 4277, 4323, 4371, 4418, 4466, 4515, 4564, 4614,
    4664, 4715, 4766, 4818, 4870, 4924, 4977, 5031, 5086, 5142,
    5198, 5254, 5311, 5369, 5428, 5487, 5547, 5607, 5668, 5730,
    5792, 5855, 5919, 5983, 6049, 6114, 6181, 6248, 6316, 6385,
    6455, 6525, 6596, 6668, 6741, 6814, 6888, 6963, 7039, 7116,
    7193, 7271, 7351, 7431, 7512, 7593, 7676, 7760, 7844, 7930,
    8016, 8103, 8192, 8281, 8371, 8462, 8554, 8647, 8742, 8837,
    8933, 9030, 9129, 9228, 9328, 9430, 9533, 9637, 9741, 9848,
    9955, 10063, 10173, 10284, 10396, 10509, 10623, 10739, 10856, 10974,
    11094, 11214, 11336, 11460, 11585, 11711, 11838, 11967, 12098, 12229,
    12363, 12497, 12633, 12771, 12910, 13051, 13193, 13336, 13482, 13628,
    13777, 13927, 14078, 14232, 14387, 14543, 14702, 14862, 15024, 15187,
    15353, 15520, 15689, 15860, 16032, 16207, 16384,
];

pub fn grain_size(normalized: f32, rate: u32) -> Option<u32> {
    if !(0.0..=1.0).contains(&normalized) || !(8000..=192000).contains(&rate) {
        return None;
    }
    let position = normalized * 256.0;
    let index = (position as usize).min(255);
    let a = f32::from(*SIZE.get(index)?);
    let b = f32::from(*SIZE.get(index + 1)?);
    Some(((a + (b - a) * (position - index as f32)) * rate as f32 / 32000.0) as u32)
}

/// Source cubic overlap target, with an explicit bounded capacity.
pub fn overlap(density: f32, capacity: usize) -> Option<f32> {
    if !(0.0..=1.0).contains(&density) || !(1..=64).contains(&capacity) {
        return None;
    }
    Some(capacity as f32 * density * density * density)
}
