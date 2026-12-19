//! One loop's buffers and state: recording, overdub takes and undo.
use rove_dsp::Ramp;

/// Frames of a partial undo restored per block: 64 k frames is a 512 kB
/// copy, tens of microseconds, so a whole 60 s loop is back within ~45
/// blocks (about 0.1 s) without ever risking one block's deadline.
const RESTORE_CHUNK: usize = 1 << 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum State {
    Empty,
    Recording,
    Playing,
    Overdubbing,
    Stopped,
}

#[derive(Clone, Copy)]
pub(super) struct Region {
    pub(super) start: usize,
    pub(super) count: usize,
}

pub(super) struct Track {
    /// Two interleaved stereo buffers; `cur` is the loop, the other holds
    /// what the last overdub replaced.
    pub(super) buffers: [Vec<f32>; 2],
    pub(super) cur: usize,
    pub(super) state: State,
    pub(super) len: usize,
    pub(super) origin: u64,
    pub(super) recorded: usize,
    /// Recording stops itself at this length (frames).
    pub(super) finish_at: Option<usize>,
    /// What to become when a recording finishes.
    pub(super) after: State,
    /// The overdub take in progress: where it started, frames written.
    pub(super) take: Option<Region>,
    pub(super) undo: Option<Region>,
    pub(super) restore: Option<(Region, usize)>,
    pub(super) level: Ramp,
    pub(super) gain: f32,
}

impl Track {
    pub(super) fn new(level: f32) -> Self {
        Self {
            buffers: [Vec::new(), Vec::new()],
            cur: 0,
            state: State::Empty,
            len: 0,
            origin: 0,
            recorded: 0,
            finish_at: None,
            after: State::Playing,
            take: None,
            undo: None,
            restore: None,
            level: Ramp::new(level),
            gain: level,
        }
    }

    pub(super) fn capacity(&self) -> usize {
        self.buffers[0].len() / 2
    }

    /// Ends an overdub take, keeping what it replaced for undo.
    pub(super) fn end_take(&mut self) {
        if let Some(take) = self.take.take() {
            if take.count > 0 {
                self.undo = Some(Region {
                    start: take.start,
                    count: take.count.min(self.len),
                });
            }
        }
    }

    pub(super) fn apply_undo(&mut self) {
        self.end_take();
        let Some(region) = self.undo.take() else {
            return;
        };
        if region.count >= self.len {
            self.cur ^= 1;
        } else {
            self.restore = Some((region, 0));
        }
    }

    /// Copy the next chunk of a partial undo back into the loop.
    pub(super) fn restore_chunk(&mut self) {
        let Some((region, done)) = self.restore else {
            return;
        };
        let end = (done + RESTORE_CHUNK).min(region.count);
        let [a, b] = &mut self.buffers;
        let (cur, saved) = if self.cur == 0 { (a, &*b) } else { (b, &*a) };
        for offset in done..end {
            let i = 2 * ((region.start + offset) % self.len);
            if let (Some(dst), Some(src)) = (cur.get_mut(i..i + 2), saved.get(i..i + 2)) {
                dst.copy_from_slice(src);
            }
        }
        self.restore = (end < region.count).then_some((region, end));
    }

    pub(super) fn sample(&self, pos: usize) -> (f32, f32) {
        let from_saved = self.restore.is_some_and(|(region, done)| {
            let offset = (pos + self.len - region.start % self.len) % self.len;
            offset >= done && offset < region.count
        });
        let buffer = &self.buffers[self.cur ^ usize::from(from_saved)];
        let i = 2 * pos;
        (
            buffer.get(i).copied().unwrap_or(0.0),
            buffer.get(i + 1).copied().unwrap_or(0.0),
        )
    }
}

/// A recording becomes a loop of what it holds (rounded as asked).
pub(super) fn finish(track: &mut Track, base: usize) {
    let len = track
        .finish_at
        .unwrap_or(track.recorded)
        .min(track.recorded);
    track.finish_at = None;
    // A later track that could not reach one whole base loop is dropped
    // rather than left out of time.
    if len == 0 || (base > 0 && !len.is_multiple_of(base)) {
        track.state = State::Empty;
        track.len = 0;
        return;
    }
    track.len = len;
    track.state = track.after;
}
