//! Independent strike parameters and smoothed stereo lane mixing.
use super::{
    kit::{LANES, VOICES_PER_LANE},
    Source,
};
use rove_dsp::Ramp;

pub const FIRST: u32 = 32;
pub const WIDTH: u32 = 10;
pub const SOURCE: u32 = 0;
pub const PITCH: u32 = 1;
pub const MATERIAL: u32 = 2;
pub const SIZE: u32 = 3;
pub const DAMP: u32 = 4;
pub const GRIT: u32 = 5;
pub const LEVEL: u32 = 6;
pub const PAN: u32 = 7;
pub const MUTE: u32 = 8;
pub const SOLO: u32 = 9;

#[derive(Clone, Copy, Debug)]
pub struct Lane {
    pub source: Source,
    pub pitch: f32,
    pub material: f32,
    pub size: f32,
    pub damp: f32,
    pub grit: f32,
    pub level: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
}

impl Lane {
    pub fn new(source: Source) -> Self {
        Self {
            source,
            pitch: 0.5,
            material: 0.5,
            size: 0.5,
            damp: 0.3,
            grit: 0.2,
            level: 1.0,
            pan: 0.5,
            mute: false,
            solo: false,
        }
    }

    fn valid(self) -> bool {
        [
            self.pitch,
            self.material,
            self.size,
            self.damp,
            self.grit,
            self.level,
            self.pan,
        ]
        .iter()
        .all(|v| (0.0..=1.0).contains(v))
    }
}

pub(super) struct LaneBank {
    lanes: [Lane; LANES],
    levels: [Ramp; LANES],
    pans: [Ramp; LANES],
}

impl LaneBank {
    pub(super) fn new(lanes: [Lane; LANES]) -> Option<Self> {
        if !lanes.iter().all(|l| l.valid()) {
            return None;
        }
        let solo = lanes.iter().any(|l| l.solo);
        Some(Self {
            lanes,
            levels: std::array::from_fn(|i| Ramp::new(Self::audible(lanes[i], solo))),
            pans: std::array::from_fn(|i| Ramp::new(lanes[i].pan)),
        })
    }

    fn audible(lane: Lane, solo: bool) -> f32 {
        if lane.mute || (solo && !lane.solo) {
            0.0
        } else {
            lane.level
        }
    }

    pub(super) fn reset(&mut self) {
        let solo = self.lanes.iter().any(|l| l.solo);
        for (i, &lane) in self.lanes.iter().enumerate() {
            self.levels[i] = Ramp::new(Self::audible(lane, solo));
            self.pans[i] = Ramp::new(lane.pan);
        }
    }

    pub(super) fn lane(&self, index: usize) -> Lane {
        self.lanes[index]
    }

    pub(super) fn set(&mut self, id: u32, value: f32, rate: u32) -> bool {
        let Some(offset) = id.checked_sub(FIRST) else {
            return false;
        };
        let index = (offset / WIDTH) as usize;
        let field = offset % WIDTH;
        let Some(lane) = self.lanes.get_mut(index) else {
            return false;
        };
        if field == SOURCE {
            if !(0.0..=10.0).contains(&value) {
                return false;
            }
            let Some(source) = Source::from_index(value.round() as usize) else {
                return false;
            };
            lane.source = source;
            return true;
        }
        if !(0.0..=1.0).contains(&value) {
            return false;
        }
        match field {
            PITCH => lane.pitch = value,
            MATERIAL => lane.material = value,
            SIZE => lane.size = value,
            DAMP => lane.damp = value,
            GRIT => lane.grit = value,
            LEVEL => lane.level = value,
            PAN => lane.pan = value,
            MUTE => lane.mute = value >= 0.5,
            SOLO => lane.solo = value >= 0.5,
            _ => return false,
        }
        let frames = rate / 200;
        if field == PAN {
            return self.pans[index].set(value, frames);
        }
        if matches!(field, LEVEL | MUTE | SOLO) {
            let solo = self.lanes.iter().any(|l| l.solo);
            for (i, &lane) in self.lanes.iter().enumerate() {
                if !self.levels[i].set(Self::audible(lane, solo), frames) {
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn mix(
        &mut self,
        samples: [[(f32, f32); VOICES_PER_LANE]; LANES],
    ) -> ((f32, f32), [f32; LANES]) {
        let (mut left, mut right) = (0.0, 0.0);
        let mut mono = [0.0; LANES];
        for (i, voices) in samples.into_iter().enumerate() {
            let gain = self.levels[i].tick();
            let value = voices.iter().map(|(sample, _)| sample).sum::<f32>() * gain;
            mono[i] = value;
            let pan = self.pans[i].tick() * 2.0 - 1.0;
            // Keep the existing mix exactly for unscattered MIDI strikes.
            if voices
                .iter()
                .all(|(sample, scatter)| *sample == 0.0 || *scatter == 0.0)
            {
                left += value * (1.0 - pan.max(0.0));
                right += value * (1.0 + pan.min(0.0));
            } else {
                for (sample, scatter) in voices {
                    let p = (pan + scatter).clamp(-1.0, 1.0);
                    left += sample * gain * (1.0 - p.max(0.0));
                    right += sample * gain * (1.0 + p.min(0.0));
                }
            }
        }
        ((left, right), mono)
    }
}
