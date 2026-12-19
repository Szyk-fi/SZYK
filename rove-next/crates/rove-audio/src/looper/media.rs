//! Loops in and out as 16-bit tracks, so a set can save its clips and
//! bring them back. Both run on the thread that owns the looper, between
//! blocks, never inside `process`; `export_track` allocates the copy.
use super::{track::State, Looper};
use rove_sdk::media::{self, Track};

impl Looper {
    /// A copy of loop `t` for saving: None while it is empty or still
    /// recording (nothing whole to save yet).
    pub fn export_track(&self, t: usize) -> Option<Track> {
        let track = self.tracks.get(t).filter(|_| t < self.count)?;
        if track.len == 0 || matches!(track.state, State::Empty | State::Recording) {
            return None;
        }
        let frames: Box<[[i16; 2]]> = (0..track.len)
            .map(|pos| {
                let (l, r) = track.sample(pos);
                [media::to_i16(l), media::to_i16(r)]
            })
            .collect();
        Track::new(self.rate as u32, frames).ok()
    }

    /// Put a saved loop into track `t`, stopped, ready to play from its
    /// start. Refused (false) when the track is not in use, the loop is
    /// longer than the track holds, or it was recorded at another rate.
    pub fn import_track(&mut self, t: usize, loaded: &Track) -> bool {
        let rate = self.rate as u32;
        let Some(track) = self.tracks.get_mut(t).filter(|_| t < self.count) else {
            return false;
        };
        let n = loaded.len();
        if n == 0 || n > track.capacity() || loaded.rate() != rate {
            return false;
        }
        track.end_take();
        let buffer = &mut track.buffers[track.cur];
        for pos in 0..n {
            let [l, r] = loaded.frame(pos as isize);
            buffer[2 * pos] = l;
            buffer[2 * pos + 1] = r;
        }
        track.len = n;
        track.state = State::Stopped;
        track.origin = self.now;
        track.recorded = n;
        track.finish_at = None;
        track.undo = None;
        track.restore = None;
        self.pending[t] = None;
        true
    }
}
