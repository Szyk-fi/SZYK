// Copyright 2012 Google Inc.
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

//! ROVE bounded polyphonic wrapper for the prepared MSFA scalar voice.
//! Original MSFA DSP is Apache-2.0; allocation and ownership policy is ROVE.
//! Events are applied between native blocks, not at arbitrary sample offsets.
use super::{fm::BLOCK, sine::Sine, tables::Tables, voice::Voice, Patch};

pub const POLYPHONY: usize = 16;

struct Slot {
    voice: Voice,
    channel: u8,
    key: u8,
    age: u64,
    last: i32,
    transition: Option<i32>,
}

pub struct Pool {
    sine: Sine,
    tables: Tables,
    slots: [Option<Slot>; POLYPHONY],
    bends: [u16; 16],
    age: u64,
}

impl Pool {
    pub fn new(rate: u32) -> Option<Self> {
        Some(Self {
            sine: Sine::new(),
            tables: Tables::new(rate)?,
            slots: core::array::from_fn(|_| None),
            bends: [8192; 16],
            age: 0,
        })
    }

    pub fn active(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    pub fn owns(&self, channel: u8, key: u8) -> bool {
        self.slots
            .iter()
            .flatten()
            .any(|slot| slot.channel == channel && slot.key == key && !slot.voice.released())
    }

    /// Retrigger the same held channel/key, otherwise prefer a free slot,
    /// then the oldest released slot, then the oldest held slot.
    /// Invalid events never replace a voice.
    pub fn note_on(&mut self, patch: &Patch, channel: u8, key: u8, velocity: u8) -> bool {
        if channel > 15 {
            return false;
        }
        let Some(mut voice) = Voice::new(patch, key, velocity, self.tables.sample_rate()) else {
            return false;
        };
        let Some(&bend) = self.bends.get(usize::from(channel)) else {
            return false;
        };
        if !voice.set_bend(bend) {
            return false;
        }
        let existing = self.slots.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|s| s.channel == channel && s.key == key && !s.voice.released())
        });
        let free = self.slots.iter().position(Option::is_none);
        let steal = || {
            self.slots
                .iter()
                .enumerate()
                .filter_map(|(i, slot)| {
                    slot.as_ref()
                        .map(|s| ((u8::from(!s.voice.released()), s.age), i))
                })
                .min_by_key(|(priority, _)| *priority)
                .map(|(_, i)| i)
        };
        let Some(index) = existing.or(free).or_else(steal) else {
            return false;
        };
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        self.age = self.age.saturating_add(1);
        let previous = slot.as_ref().map(|s| s.last);
        *slot = Some(Slot {
            voice,
            channel,
            key,
            age: self.age,
            last: previous.unwrap_or(0),
            transition: previous,
        });
        true
    }

    pub fn note_off(&mut self, channel: u8, key: u8) -> bool {
        if channel > 15 || key > 127 {
            return false;
        }
        for slot in self.slots.iter_mut().flatten() {
            if slot.channel == channel && slot.key == key && !slot.voice.released() {
                slot.voice.release();
            }
        }
        true
    }

    pub fn all_notes_off(&mut self, channel: u8) -> bool {
        if channel > 15 {
            return false;
        }
        for slot in self.slots.iter_mut().flatten() {
            if slot.channel == channel {
                slot.voice.release();
            }
        }
        true
    }

    /// Per-channel 14-bit bend applies to current and future notes.
    pub fn pitch_bend(&mut self, channel: u8, value: u16) -> bool {
        if value > 16383 {
            return false;
        }
        let Some(bend) = self.bends.get_mut(usize::from(channel)) else {
            return false;
        };
        *bend = value;
        for slot in self.slots.iter_mut().flatten() {
            if slot.channel == channel {
                slot.voice.set_bend(value);
            }
        }
        true
    }

    /// Hard reset for explicit panic/reprepare commands, not ordinary release.
    pub fn reset(&mut self) {
        self.slots.fill_with(|| None);
        self.age = 0;
        self.bends.fill(8192);
    }

    /// Sum native Q24 mono blocks in i64 without clipping or hidden gain
    /// normalization. The caller owns the final mix/headroom policy.
    pub fn render(&mut self) -> Option<[i64; BLOCK]> {
        let mut output = [0_i64; BLOCK];
        for slot in &mut self.slots {
            if let Some(s) = slot {
                let block = s.voice.render(&self.sine, &self.tables)?;
                let transition = s.transition.take();
                for (i, (out, sample)) in output.iter_mut().zip(block).enumerate() {
                    let sample = if let Some(previous) = transition {
                        let n = i as i64;
                        let length = (BLOCK - 1) as i64;
                        ((i64::from(previous) * (length - n) + i64::from(sample) * n) / length)
                            as i32
                    } else {
                        sample
                    };
                    s.last = sample;
                    *out += i64::from(sample);
                }
                if s.voice.silent_release() {
                    *slot = None;
                }
            }
        }
        Some(output)
    }
}
