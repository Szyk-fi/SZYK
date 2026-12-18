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

//! Adapted sndkit bezier, pinned f85a5437de51a6f142e4e0c637e7b28aa770c11a.

const LAST: usize = 256;

/// Prepared quadratic Bezier mapping with (0,0) and (1,1) endpoints.
/// Preparation solves the monotone x coordinate by bounded bisection;
/// sample processing is a two-point table interpolation. Near vertical
/// endpoint tangents this approximation is less accurate between knots.
pub struct BezierMap {
    points: [f32; LAST + 1],
}

impl BezierMap {
    pub fn new(cx: f32, cy: f32) -> Option<Self> {
        if !(0.0..=1.0).contains(&cx) || !(0.0..=1.0).contains(&cy) {
            return None;
        }
        let mut points = [0.0; LAST + 1];
        for (index, point) in points.iter_mut().enumerate() {
            if index == 0 || index == LAST {
                *point = index as f32 / LAST as f32;
                continue;
            }
            let x = index as f64 / LAST as f64;
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..32 {
                let t = (low + high) * 0.5;
                let tx = 2.0 * (1.0 - t) * t * f64::from(cx) + t * t;
                if tx < x {
                    low = t;
                } else {
                    high = t;
                }
            }
            let t = (low + high) * 0.5;
            *point = (2.0 * (1.0 - t) * t * f64::from(cy) + t * t) as f32;
        }
        Some(Self { points })
    }

    pub fn tick(&self, x: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&x) {
            return None;
        }
        let position = x * LAST as f32;
        let i = (position as usize).min(LAST - 1);
        let fraction = position - i as f32;
        let a = *self.points.get(i)?;
        let b = *self.points.get(i + 1)?;
        Some(a + (b - a) * fraction)
    }
}
