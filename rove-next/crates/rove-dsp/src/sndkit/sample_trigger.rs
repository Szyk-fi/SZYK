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

//! sndkit dsp/tsmp.org; revision f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! A one-shot sample reader over immutable caller-owned memory.

/// Linear-interpolated forward sampling. The final table element is a guard
/// point, not a separately played sample (same boundary as the source).
/// A true trigger starts from zero; sustained true restarts every sample.
pub struct TriggerSample<'a> {
    table: &'a [f32],
    position: Option<f64>,
}

impl<'a> TriggerSample<'a> {
    /// Supply at least one playable sample and one trailing guard sample.
    pub fn new(table: &'a [f32]) -> Option<Self> {
        if table.len() < 2 || table.len() > u32::MAX as usize {
            return None;
        }
        Some(Self {
            table,
            position: None,
        })
    }

    pub fn reset(&mut self) {
        self.position = None;
    }

    pub fn active(&self) -> bool {
        self.position.is_some()
    }

    /// Speed is table samples per output sample in 0..=16. Zero holds the
    /// position. Invalid control has no side effects; invalid audio is zeroed.
    pub fn tick(&mut self, trigger: bool, speed: f64) -> Option<f32> {
        if !(0.0..=16.0).contains(&speed) {
            return None;
        }
        if trigger {
            self.position = Some(0.0);
        }
        let Some(position) = self.position else {
            return Some(0.0);
        };
        let index = position as usize;
        let fraction = position - index as f64;
        let a = f64::from(crate::finite_sample(*self.table.get(index)?));
        let b = f64::from(crate::finite_sample(
            *self.table.get(index.checked_add(1)?)?,
        ));
        let output = a + (b - a) * fraction;
        let next = position + speed;
        self.position = (next < (self.table.len() - 1) as f64).then_some(next);
        Some(crate::finite_sample(output as f32))
    }
}
