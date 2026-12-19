//! Long immutable audio (a DJ track, a backing take) handed to a processor
//! between blocks. Decoding and allocation happen on a loader thread; the
//! processor only reads frames. 16-bit storage halves the memory of a long
//! track; it is the resolution of the CD-quality files DJs mostly play.
use std::sync::Arc;

/// 20 minutes at 48 kHz: longer than nearly any single track or mix.
pub const MAX_TRACK_FRAMES: usize = 20 * 60 * 48_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Format,
    Capacity,
}

pub struct Track {
    rate: u32,
    frames: Box<[[i16; 2]]>,
}

impl std::fmt::Debug for Track {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Track")
            .field("rate", &self.rate)
            .field("frames", &self.frames.len())
            .finish()
    }
}

impl Track {
    pub fn new(rate: u32, frames: Box<[[i16; 2]]>) -> Result<Self, Error> {
        if !(8000..=192_000).contains(&rate) || frames.is_empty() {
            return Err(Error::Format);
        }
        if frames.len() > MAX_TRACK_FRAMES {
            return Err(Error::Capacity);
        }
        Ok(Self { rate, frames })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn seconds(&self) -> f64 {
        self.frames.len() as f64 / f64::from(self.rate)
    }

    /// One frame as floats in -1..1; out of range reads silence, so a
    /// play head that runs off either end needs no special case.
    #[inline]
    pub fn frame(&self, index: isize) -> [f32; 2] {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.frames.get(i))
            .map_or([0.0; 2], |&[l, r]| {
                [f32::from(l) / 32768.0, f32::from(r) / 32768.0]
            })
    }
}

/// Convert a float sample to 16 bits, clamped, rounded.
pub fn to_i16(sample: f32) -> i16 {
    if sample.is_finite() {
        (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16
    } else {
        0
    }
}

pub type Shared = Arc<Track>;
