//! Phrase looper: four stereo tracks that record, overdub, undo and stay in
//! time with each other, the way a busker's loop pedal does.
//!
//! Timing model: one frame counter runs for the whole looper. The first
//! loop recorded while every track is empty sets the base length. A later
//! track keeps recording past its stop press until it is a whole number of
//! base loops long, so every track lines up with the first one however
//! sloppy the press was. Each track plays at `(now - origin) % len`, where
//! `origin` is the frame its recording started on.
//!
//! Undo keeps one level per track without copying a whole loop on the
//! audio thread. While overdubbing, the first pass over each frame saves the
//! old sample in the track's second buffer. If the take covered the whole
//! loop, undo just swaps buffers. If it covered part, undo restores that
//! part a bounded chunk per block, and playback reads unrestored frames
//! from the saved copy, so the old loop is heard at once.
//!
//! All memory is allocated in `prepare`. Commands are parameters (a mode
//! per track) because that is what the host sends live; a command that
//! makes no sense for the track's state is accepted and ignored, never an
//! error, so a footswitch can be pressed at any time.
use rove_dsp::{finite_sample, Ramp};
use track::{finish, Region, State, Track};

mod track;
use rove_sdk::{AudioConfig, PrepareError, Processor};

mod media;
mod numbers;
pub use numbers::*;

pub struct Looper {
    tracks: [Track; MAX_TRACKS],
    /// Tracks in use; the rest never get buffers and ignore commands.
    count: usize,
    dry: f32,
    dry_ramp: Ramp,
    now: u64,
    /// Base loop length in frames; 0 until the first loop is recorded.
    base: usize,
    rate: f32,
    smoothing: u32,
    seconds: usize,
    queue_in: u64,
    /// A command waiting for its frame: (mode, value of `now` it fires at).
    pending: [Option<(u8, u64)>; MAX_TRACKS],
    record_frames: usize,
}

impl Looper {
    pub fn new(levels: [f32; TRACKS], dry: f32) -> Option<Self> {
        Self::with_seconds(levels, dry, MAX_SECONDS)
    }

    /// A looper whose tracks hold `seconds` each (1..=MAX_SECONDS).
    pub fn with_seconds(levels: [f32; TRACKS], dry: f32, seconds: usize) -> Option<Self> {
        Self::with_tracks(&levels, dry, seconds)
    }

    /// A looper of `levels.len()` tracks (1..=MAX_TRACKS), `seconds` each.
    pub fn with_tracks(levels: &[f32], dry: f32, seconds: usize) -> Option<Self> {
        if !levels.iter().chain([&dry]).all(|v| (0.0..=1.0).contains(v))
            || !(1..=MAX_SECONDS).contains(&seconds)
            || !(1..=MAX_TRACKS).contains(&levels.len())
        {
            return None;
        }
        Some(Self {
            seconds,
            count: levels.len(),
            queue_in: 0,
            pending: [None; MAX_TRACKS],
            record_frames: 0,
            tracks: std::array::from_fn(|t| Track::new(levels.get(t).copied().unwrap_or(0.0))),
            dry,
            dry_ramp: Ramp::new(dry),
            now: 0,
            base: 0,
            rate: 0.0,
            smoothing: 0,
        })
    }

    fn command(&mut self, t: usize, mode: u8) {
        if t >= self.count {
            return;
        }
        if self.queue_in > 0 {
            self.pending[t] = Some((mode, self.now.wrapping_add(self.queue_in)));
            self.queue_in = 0;
            return;
        }
        self.run(t, mode);
    }

    fn run(&mut self, t: usize, mode: u8) {
        if let Some(p) = self.pending.get_mut(t) {
            *p = None;
        }
        let synced = self.record_frames > 0;
        let base = if synced { 0 } else { self.base };
        let record_frames = self.record_frames;
        let now = self.now;
        let Some(track) = self.tracks.get_mut(t) else {
            return;
        };
        let wanted = match mode {
            STOP => State::Stopped,
            PLAY => State::Playing,
            OVERDUB => State::Overdubbing,
            RECORD => {
                track.end_take();
                track.state = State::Recording;
                track.origin = now;
                track.recorded = 0;
                track.len = 0;
                track.finish_at = synced.then(|| record_frames.min(track.capacity()));
                track.after = State::Playing;
                track.undo = None;
                track.restore = None;
                self.reset_base_if_empty();
                return;
            }
            CLEAR => {
                track.end_take();
                track.state = State::Empty;
                track.len = 0;
                track.undo = None;
                track.restore = None;
                track.finish_at = None;
                self.reset_base_if_empty();
                return;
            }
            UNDO => {
                if track.state == State::Overdubbing {
                    track.state = State::Playing;
                }
                if track.len > 0 {
                    track.apply_undo();
                }
                return;
            }
            _ => return,
        };
        match track.state {
            State::Empty => {}
            State::Recording => {
                track.after = wanted;
                if synced && track.finish_at.is_some() {
                    // The take runs to its bar length; the press only says
                    // what to do after it.
                } else if base == 0 {
                    finish(track, base);
                } else {
                    // Run on to the next whole number of base loops.
                    let loops = track.recorded.div_ceil(base).max(1);
                    let fit = (track.capacity() / base).max(1);
                    track.finish_at = Some(loops.min(fit) * base);
                }
            }
            _ => {
                if track.state == State::Overdubbing && wanted != State::Overdubbing {
                    track.end_take();
                }
                // Synced (studio) clips start from their beginning when
                // launched, as clips do in a session view.
                if synced && track.state == State::Stopped && wanted == State::Playing {
                    track.origin = now;
                }
                track.state = wanted;
            }
        }
        if base == 0 && !synced {
            if let Some(t) = self.tracks.get(t) {
                if t.len > 0 {
                    self.base = t.len;
                }
            }
        }
    }

    fn reset_base_if_empty(&mut self) {
        if self.tracks.iter().all(|t| t.len == 0) {
            self.base = 0;
        }
    }

    fn track_report(&self, t: usize, what: u32) -> Option<f32> {
        let track = self.tracks.get(t)?;
        let rate = self.rate.max(1.0);
        Some(match what {
            STATUS => match track.state {
                State::Empty => EMPTY,
                State::Stopped => STOPPED,
                State::Playing => PLAYING,
                State::Recording => RECORDING,
                State::Overdubbing => OVERDUBBING,
            },
            POSITION if track.len > 0 => {
                let pos = (self.now.wrapping_sub(track.origin) % track.len as u64) as f32;
                pos / track.len as f32
            }
            POSITION => 0.0,
            SECONDS if track.state == State::Recording => track.recorded as f32 / rate,
            SECONDS => track.len as f32 / rate,
            CAN_UNDO => f32::from(u8::from(track.undo.is_some() || track.take.is_some())),
            _ => return None,
        })
    }
}

impl Processor for Looper {
    fn export(&self, slot: u32) -> Option<rove_sdk::media::Track> {
        self.export_track(slot as usize)
    }

    fn load(
        &mut self,
        slot: u32,
        track: rove_sdk::media::Shared,
    ) -> Result<Option<rove_sdk::media::Shared>, rove_sdk::media::Shared> {
        if self.import_track(slot as usize, &track) {
            Ok(Some(track))
        } else {
            Err(track)
        }
    }

    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate as f32;
        self.smoothing = (self.rate * 0.01).round() as u32;
        let frames = config.sample_rate as usize * self.seconds;
        for track in self.tracks.iter_mut().take(self.count) {
            *track = Track::new(track.gain);
            track.buffers = [vec![0.0; frames * 2], vec![0.0; frames * 2]];
        }
        self.dry_ramp = Ramp::new(self.dry);
        self.now = 0;
        self.base = 0;
        self.pending = [None; MAX_TRACKS];
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for track in &mut self.tracks {
            track.restore_chunk();
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            for t in 0..self.count {
                if let Some((mode, at)) = self.pending[t] {
                    if at == self.now {
                        self.run(t, mode);
                    }
                }
            }
            let base = if self.record_frames > 0 { 0 } else { self.base };
            let (in_l, in_r) = (finite_sample(*l), finite_sample(*r));
            let dry = self.dry_ramp.tick();
            let (mut out_l, mut out_r) = (in_l * dry, in_r * dry);
            let mut finished = None;
            for (t, track) in self.tracks.iter_mut().enumerate() {
                let level = track.level.tick();
                match track.state {
                    State::Empty => {}
                    State::Recording => {
                        let i = 2 * track.recorded;
                        if let Some(frame) = track.buffers[track.cur].get_mut(i..i + 2) {
                            frame.copy_from_slice(&[in_l, in_r]);
                            track.recorded += 1;
                        }
                        let full = track.recorded >= track.capacity();
                        let due = track.finish_at.is_some_and(|n| track.recorded >= n);
                        if full || due {
                            if full && track.finish_at.is_none() {
                                track.after = State::Playing;
                                if let Some(loops) = track.recorded.checked_div(base) {
                                    track.finish_at = Some(loops.max(1) * base);
                                }
                            }
                            finish(track, base);
                            finished = finished.or(Some(t));
                        }
                    }
                    State::Playing | State::Overdubbing | State::Stopped => {
                        let len = track.len;
                        let pos = (self.now.wrapping_sub(track.origin) % len as u64) as usize;
                        let (s_l, s_r) = track.sample(pos);
                        if track.state != State::Stopped {
                            out_l += s_l * level;
                            out_r += s_r * level;
                        }
                        if track.state == State::Overdubbing && track.restore.is_none() {
                            let take = track.take.get_or_insert(Region {
                                start: pos,
                                count: 0,
                            });
                            let first_pass = take.count < len;
                            take.count = take.count.saturating_add(1);
                            let i = 2 * pos;
                            let [a, b] = &mut track.buffers;
                            let (cur, saved) = if track.cur == 0 { (a, b) } else { (b, a) };
                            if let Some(frame) = cur.get_mut(i..i + 2) {
                                if first_pass {
                                    if let Some(old) = saved.get_mut(i..i + 2) {
                                        old.copy_from_slice(frame);
                                    }
                                }
                                frame[0] = finite_sample(frame[0] + in_l);
                                frame[1] = finite_sample(frame[1] + in_r);
                            }
                        }
                    }
                }
            }
            if let Some(t) = finished {
                if self.base == 0 && self.record_frames == 0 {
                    self.base = self.tracks.get(t).map_or(0, |t| t.len);
                }
            }
            self.now = self.now.wrapping_add(1);
            *l = finite_sample(out_l);
            *r = finite_sample(out_r);
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        match id {
            // Whole frames only, and never more than a track holds, so a
            // bad value is refused instead of queuing forever.
            QUEUE_IN | RECORD_FRAMES
                if value >= 0.0
                    && value.fract() == 0.0
                    && value <= (self.seconds as f32 * self.rate.max(1.0)) =>
            {
                if id == QUEUE_IN {
                    self.queue_in = value as u64;
                } else {
                    self.record_frames = value as usize;
                }
                true
            }
            DRY if (0.0..=1.0).contains(&value) => {
                self.dry = value;
                self.dry_ramp.set(value, self.smoothing)
            }
            _ if (id as usize) < self.count * 4 => {
                let t = id as usize / 4;
                match id % 4 {
                    MODE if (0.0..=5.0).contains(&value) => {
                        self.command(t, value.round() as u8);
                        true
                    }
                    LEVEL if (0.0..=1.0).contains(&value) => {
                        let smoothing = self.smoothing;
                        self.tracks.get_mut(t).is_some_and(|track| {
                            track.gain = value;
                            track.level.set(value, smoothing)
                        })
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn report(&self, id: u32) -> Option<f32> {
        if id == BASE_SECONDS {
            return Some(self.base as f32 / self.rate.max(1.0));
        }
        if (QUEUED..QUEUED + self.count as u32).contains(&id) {
            let t = (id - QUEUED) as usize;
            return Some(f32::from(u8::from(self.pending[t].is_some())));
        }
        if (id as usize) < self.count * 4 {
            return self.track_report(id as usize / 4, id % 4);
        }
        None
    }
}
