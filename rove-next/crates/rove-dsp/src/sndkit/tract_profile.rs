// The MIT License (MIT)
//
// Copyright (c) 2022 Paul Batchelor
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

//! sndkit vowshape.org distinct-region model, pinned
//! f85a5437de51a6f142e4e0c637e7b28aa770c11a.

/// Fill a relative-diameter profile with eight acoustic regions, retaining
/// source weights 2:1:2:4:4:2:1:2. The last region absorbs rounding remainder.
/// Values obey the positive-diameter contract of ROVE's oral waveguide.
pub fn tract_regions(profile: &mut [f32], diameters: [f32; 8]) -> Option<()> {
    if !(18..=4096).contains(&profile.len()) || diameters.iter().any(|v| !(0.1..=4.0).contains(v)) {
        return None;
    }
    let count = profile.len();
    let weights = [2, 1, 2, 4, 4, 2, 1, 2];
    let mut offset = 0;
    for (index, (diameter, weight)) in diameters.into_iter().zip(weights).enumerate() {
        let len = if index == 7 {
            count - offset
        } else {
            count * weight / 18
        };
        profile.get_mut(offset..offset + len)?.fill(diameter);
        offset += len;
    }
    Some(())
}
