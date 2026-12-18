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

pub const TRACKS: usize = 4;
/// Longest loop a track holds. 60 s of stereo, twice for undo, is 46 MB a
/// track at 48 kHz: small next to the device's 8 GB.
pub const MAX_SECONDS: usize = 60;

/// Per-track mode parameter: `track * 4 + MODE`.
pub const MODE: u32 = 0;
/// Per-track playback level parameter: `track * 4 + LEVEL`.
pub const LEVEL: u32 = 1;
/// How loud the live input passes through, 0..1.
pub const DRY: u32 = 16;

pub const STOP: u8 = 0;
pub const PLAY: u8 = 1;
pub const RECORD: u8 = 2;
pub const OVERDUB: u8 = 3;
pub const CLEAR: u8 = 4;
pub const UNDO: u8 = 5;

/// Report ids, read back with [`Processor::report`]: `track * 4 + n`.
pub const STATUS: u32 = 0;
pub const POSITION: u32 = 1;
pub const SECONDS: u32 = 2;
pub const CAN_UNDO: u32 = 3;
/// The base loop's length in seconds (0 while every track is empty).
pub const BASE_SECONDS: u32 = 16;

/// Values of the STATUS report.
pub const EMPTY: f32 = 0.0;
pub const STOPPED: f32 = 1.0;
pub const PLAYING: f32 = 2.0;
pub const RECORDING: f32 = 3.0;
pub const OVERDUBBING: f32 = 4.0;

pub fn buffer_bytes(rate: u32) -> u64 {
    // TRACKS tracks x 2 buffers x 2 channels.
    (TRACKS * 2 * 2 * MAX_SECONDS) as u64 * u64::from(rate) * std::mem::size_of::<f32>() as u64
}

pub struct Looper {
    tracks: [Track; TRACKS],
    dry: f32,
    dry_ramp: Ramp,
    now: u64,
    /// Base loop length in frames; 0 until the first loop is recorded.
    base: usize,
    rate: f32,
    smoothing: u32,
}

impl Looper {
    pub fn new(levels: [f32; TRACKS], dry: f32) -> Option<Self> {
        if !levels.iter().chain([&dry]).all(|v| (0.0..=1.0).contains(v)) {
            return None;
        }
        Some(Self {
            tracks: levels.map(Track::new),
            dry,
            dry_ramp: Ramp::new(dry),
            now: 0,
            base: 0,
            rate: 0.0,
            smoothing: 0,
        })
    }

    fn command(&mut self, t: usize, mode: u8) {
        let base = self.base;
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
                track.finish_at = None;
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
                if base == 0 {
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
                track.state = wanted;
            }
        }
        if base == 0 {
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
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate as f32;
        self.smoothing = (self.rate * 0.01).round() as u32;
        let frames = config.sample_rate as usize * MAX_SECONDS;
        for track in &mut self.tracks {
            *track = Track::new(track.gain);
            track.buffers = [vec![0.0; frames * 2], vec![0.0; frames * 2]];
        }
        self.dry_ramp = Ramp::new(self.dry);
        self.now = 0;
        self.base = 0;
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for track in &mut self.tracks {
            track.restore_chunk();
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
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
                                if let Some(loops) = track.recorded.checked_div(self.base) {
                                    track.finish_at = Some(loops.max(1) * self.base);
                                }
                            }
                            finish(track, self.base);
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
                if self.base == 0 {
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
            DRY if (0.0..=1.0).contains(&value) => {
                self.dry = value;
                self.dry_ramp.set(value, self.smoothing)
            }
            _ if (id as usize) < TRACKS * 4 => {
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
        if (id as usize) < TRACKS * 4 {
            return self.track_report(id as usize / 4, id % 4);
        }
        None
    }
}
