//! Offline wavetable editing. All edits operate on the exact cartridge PCM.
use crate::wave_asset::Kind;
use rove_audio::sample;

pub const CYCLES: usize = 64;
pub const POINTS: usize = 128;
pub const MAX_CYCLE_FRAMES: usize = 16_384;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Left,
    Right,
    Mix,
}

pub struct Editor {
    pcm: [u8; CYCLES * POINTS],
}

fn quantize(value: f32) -> u8 {
    (value.clamp(-1.0, 127.0 / 128.0) * 128.0).round() as i8 as u8
}

fn valid(points: &[f32]) -> bool {
    points.iter().all(|v| (-1.0..=1.0).contains(v))
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            pcm: [0; CYCLES * POINTS],
        }
    }
}

impl Editor {
    pub fn from_asset(text: &str) -> Option<Self> {
        Some(Self {
            pcm: Kind::Wavetable.decode(text)?.try_into().ok()?,
        })
    }

    pub fn asset(&self) -> Option<String> {
        Kind::Wavetable.encode(&self.pcm)
    }

    pub fn cycle(&self, index: usize) -> Option<[f32; POINTS]> {
        let row = self.pcm.as_chunks::<POINTS>().0.get(index)?;
        Some(row.map(|v| f32::from(v as i8) / 128.0))
    }

    /// Periodic linear resampling; the last point wraps to the first.
    /// Input must represent one complete cycle with no duplicated endpoint.
    pub fn set_cycle(&mut self, index: usize, points: &[f32]) -> Option<()> {
        if !(2..=MAX_CYCLE_FRAMES).contains(&points.len()) || !valid(points) {
            return None;
        }
        let row = self.pcm.as_chunks_mut::<POINTS>().0.get_mut(index)?;
        for (i, dst) in row.iter_mut().enumerate() {
            let position = i * points.len();
            let a = position / POINTS;
            let b = (a + 1) % points.len();
            let fraction = (position % POINTS) as f32 / POINTS as f32;
            *dst = quantize(points[a] + (points[b] - points[a]) * fraction);
        }
        Some(())
    }

    /// Import exactly one or 64 consecutive equal-length cycles from WAV.
    /// One cycle is copied across the bank. No pitch detection or guessing.
    pub fn from_wav(bytes: &[u8], cycle_frames: usize, channel: Channel) -> Option<Self> {
        if !(2..=MAX_CYCLE_FRAMES).contains(&cycle_frames) {
            return None;
        }
        let source = sample::decode(bytes).ok()?;
        let count = source.frames().len();
        if count != cycle_frames && count != cycle_frames * CYCLES {
            return None;
        }
        let mut editor = Self::default();
        for (index, chunk) in source.frames().chunks_exact(cycle_frames).enumerate() {
            let points: Vec<_> = chunk
                .iter()
                .map(|&[l, r]| match channel {
                    Channel::Left => l,
                    Channel::Right => r,
                    Channel::Mix => (l + r) * 0.5,
                })
                .collect();
            editor.set_cycle(index, &points)?;
        }
        if count == cycle_frames {
            let row = *editor.pcm.as_chunks::<POINTS>().0.first()?;
            for dst in editor.pcm.as_chunks_mut::<POINTS>().0 {
                *dst = row;
            }
        }
        Some(editor)
    }

    /// Fill the inclusive range with a morph between its existing endpoints.
    pub fn interpolate(&mut self, first: usize, last: usize) -> Option<()> {
        if first >= last || last >= CYCLES {
            return None;
        }
        let a = self.cycle(first)?;
        let b = self.cycle(last)?;
        for i in first + 1..last {
            let t = (i - first) as f32 / (last - first) as f32;
            let points: [f32; POINTS] = std::array::from_fn(|j| a[j] + (b[j] - a[j]) * t);
            self.set_cycle(i, &points)?;
        }
        Some(())
    }

    pub fn normalize(&mut self, index: usize) -> Option<()> {
        let mut points = self.cycle(index)?;
        let mean = points.iter().sum::<f32>() / POINTS as f32;
        for v in &mut points {
            *v -= mean;
        }
        let peak = points.iter().fold(0.0_f32, |p, v| p.max(v.abs()));
        if peak > 0.0 {
            for v in &mut points {
                *v /= peak;
            }
        }
        self.set_cycle(index, &points)
    }

    pub fn draw(
        &mut self,
        cycle: usize,
        start: usize,
        end: usize,
        from: f32,
        to: f32,
    ) -> Option<()> {
        if start > end || end >= POINTS || !valid(&[from, to]) {
            return None;
        }
        let mut points = self.cycle(cycle)?;
        for (i, point) in points.iter_mut().enumerate().take(end + 1).skip(start) {
            let t = (i - start) as f32 / (end - start).max(1) as f32;
            *point = from + (to - from) * t;
        }
        self.set_cycle(cycle, &points)
    }
}
