//! One DJ deck: a play head over a loaded track with tempo, nudge, cue,
//! seek and a manual loop. Pure DSP: no allocation; the track arrives by
//! `load` between blocks.
mod chop;
mod grid;
mod hot;

pub use chop::{ChopMode, SLICES};
pub use hot::HOT_CUES;

use rove_sdk::media::{Shared, Track};

/// Fade length for starts, stops and jumps: 2 ms at 48 kHz, short enough
/// to feel instant, long enough that a jump into a loud passage is no click.
const DECLICK: u32 = 96;
/// Nudge (a jog wheel's bend) at full deflection: +-4 %.
const NUDGE: f64 = 0.04;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pending {
    None,
    Stop,
    Jump(f64),
    JumpStop(f64),
    /// Jump to the slip head once silent (a released slip or roll).
    Slip,
}

pub struct Deck {
    track: Option<Shared>,
    output_rate: f64,
    /// Play head in track frames.
    position: f64,
    playing: bool,
    /// Tempo offset as a ratio (0.08 is +8 %).
    tempo: f64,
    nudge: f64,
    cue: f64,
    /// Held cue while stopped: plays from the cue and returns on release
    /// (the cue-preview of a CDJ).
    previewing: bool,
    loop_in: Option<f64>,
    loop_out: Option<f64>,
    looping: bool,
    gain: f32,
    target: f32,
    pending: Pending,
    /// Beat grid from the loader's analysis: BPM at tempo 0 (0 = none)
    /// and the frame of a downbeat.
    bpm: f64,
    anchor: f64,
    /// Sync's small speed correction that holds the phase.
    bias: f64,
    /// Beat chop: the frame where the 16 slices start, the pad held, the
    /// pad mode, and the head that runs on underneath while slipping.
    chop: Option<f64>,
    held: Option<chop::Held>,
    chop_mode: ChopMode,
    slip: Option<f64>,
    /// Hot cue frames.
    hot: [Option<f64>; hot::HOT_CUES],
}

impl Deck {
    pub fn new(output_rate: u32) -> Self {
        Self {
            track: None,
            output_rate: f64::from(output_rate.max(1)),
            position: 0.0,
            playing: false,
            tempo: 0.0,
            nudge: 0.0,
            cue: 0.0,
            previewing: false,
            loop_in: None,
            loop_out: None,
            looping: false,
            gain: 0.0,
            target: 0.0,
            pending: Pending::None,
            bpm: 0.0,
            anchor: 0.0,
            bias: 0.0,
            chop: None,
            held: None,
            chop_mode: ChopMode::Trigger,
            slip: None,
            hot: [None; hot::HOT_CUES],
        }
    }

    pub fn set_output_rate(&mut self, rate: u32) {
        self.output_rate = f64::from(rate.max(1));
    }

    /// A new track starts stopped at its top, cue at the top, no loop.
    pub fn load(&mut self, track: Shared) -> Option<Shared> {
        self.position = 0.0;
        self.cue = 0.0;
        self.playing = false;
        self.previewing = false;
        self.loop_in = None;
        self.loop_out = None;
        self.looping = false;
        self.gain = 0.0;
        self.target = 0.0;
        self.pending = Pending::None;
        self.bpm = 0.0;
        self.anchor = 0.0;
        self.bias = 0.0;
        self.chop = None;
        self.held = None;
        self.slip = None;
        self.hot = [None; hot::HOT_CUES];
        self.track.replace(track)
    }

    pub fn track(&self) -> Option<&Track> {
        self.track.as_deref()
    }

    pub fn playing(&self) -> bool {
        self.playing && !matches!(self.pending, Pending::Stop | Pending::JumpStop(_))
    }

    pub fn seconds(&self) -> f64 {
        self.track
            .as_ref()
            .map_or(0.0, |t| self.position / f64::from(t.rate()))
    }

    pub fn cue_seconds(&self) -> f64 {
        self.track
            .as_ref()
            .map_or(0.0, |t| self.cue / f64::from(t.rate()))
    }

    pub fn looping(&self) -> bool {
        self.looping
    }

    pub fn set_tempo(&mut self, ratio: f64) {
        self.tempo = ratio.clamp(-0.5, 0.5);
    }

    pub fn set_nudge(&mut self, amount: f64) {
        self.nudge = amount.clamp(-1.0, 1.0) * NUDGE;
    }

    /// The speed the play head moves, in track frames per output frame.
    pub fn speed(&self) -> f64 {
        self.track.as_ref().map_or(0.0, |t| {
            f64::from(t.rate()) / self.output_rate
                * (1.0 + self.tempo)
                * (1.0 + self.nudge)
                * (1.0 + self.bias)
        })
    }

    pub fn play(&mut self, on: bool) {
        if self.track.is_none() {
            return;
        }
        if on {
            if self.pending == Pending::Stop {
                self.pending = Pending::None;
            }
            self.playing = true;
            self.previewing = false;
            self.target = 1.0;
        } else if self.playing {
            self.pending = Pending::Stop;
            self.target = 0.0;
        }
    }

    /// CDJ cue: while playing, back to the cue point and stop; while
    /// stopped, set the cue here and preview from it as long as it is held.
    pub fn cue(&mut self, down: bool) {
        if self.track.is_none() {
            return;
        }
        match (down, self.playing() && !self.previewing) {
            (true, true) => self.jump_and_stop(self.cue),
            (true, false) => {
                self.cue = self.position;
                self.previewing = true;
                self.playing = true;
                self.target = 1.0;
            }
            (false, _) if self.previewing => {
                self.previewing = false;
                self.jump_and_stop(self.cue);
            }
            _ => {}
        }
    }

    fn jump_and_stop(&mut self, to: f64) {
        if self.playing {
            self.pending = Pending::JumpStop(to);
            self.target = 0.0;
        } else {
            self.position = to;
        }
    }

    /// Jump to a point (0..1 of the track), keeping play state.
    pub fn seek(&mut self, fraction: f64) {
        let Some(track) = &self.track else { return };
        let to = fraction.clamp(0.0, 1.0) * track.len() as f64;
        self.jump(to);
    }

    pub fn loop_in(&mut self) {
        self.loop_in = Some(self.position);
        self.loop_out = None;
        self.looping = false;
    }

    /// Close the loop here and start looping.
    pub fn loop_out(&mut self) {
        if let Some(start) = self.loop_in.filter(|&s| self.position > s + 64.0) {
            self.loop_out = Some(self.position);
            self.looping = true;
            self.pending = Pending::Jump(start);
            self.target = 0.0;
        }
    }

    pub fn loop_exit(&mut self) {
        self.looping = false;
    }

    /// Re-enter the last loop.
    pub fn reloop(&mut self) {
        if let (Some(start), Some(_)) = (self.loop_in, self.loop_out) {
            self.looping = true;
            self.pending = Pending::Jump(start);
            self.target = 0.0;
        }
    }

    /// Add this deck into the buffers (it mixes, it does not overwrite).
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(track) = self.track.clone() else {
            return;
        };
        let speed = self.speed();
        let step = 1.0 / DECLICK as f32;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if !self.playing {
                break;
            }
            // Fade toward the target; act on a pending stop or jump once
            // silent, then fade back in after a jump.
            if self.gain < self.target {
                self.gain = (self.gain + step).min(self.target);
            } else if self.gain > self.target {
                self.gain = (self.gain - step).max(self.target);
            }
            if self.gain == 0.0 {
                match std::mem::replace(&mut self.pending, Pending::None) {
                    Pending::Stop => {
                        self.playing = false;
                        continue;
                    }
                    Pending::JumpStop(to) => {
                        self.position = to;
                        self.playing = false;
                        continue;
                    }
                    Pending::Jump(to) => {
                        self.position = to;
                        self.target = 1.0;
                    }
                    Pending::Slip => {
                        if let Some(to) = self.slip.take() {
                            self.position = to;
                        }
                        self.target = 1.0;
                    }
                    Pending::None => {}
                }
            }
            let [a, b] = hermite(&track, self.position);
            *l += a * self.gain;
            *r += b * self.gain;
            self.position += speed;
            if let Some(shadow) = &mut self.slip {
                *shadow += speed;
            }
            if let (true, Some(start), Some(end)) = (self.looping, self.loop_in, self.loop_out) {
                if self.position >= end {
                    // Loops wrap exactly, without a fade: the material at
                    // both ends is the same music, and a dip would pump.
                    self.position = start + (self.position - end);
                }
            }
            if self.position >= track.len() as f64 {
                self.position = track.len() as f64;
                self.playing = false;
                self.gain = 0.0;
            }
        }
    }
}

/// 4-point, 3rd-order Hermite interpolation: smooth enough that pitching a
/// track does not add the grit linear interpolation does.
fn hermite(track: &Track, position: f64) -> [f32; 2] {
    let i = position.floor() as isize;
    let t = (position - position.floor()) as f32;
    let (xm1, x0, x1, x2) = (
        track.frame(i - 1),
        track.frame(i),
        track.frame(i + 1),
        track.frame(i + 2),
    );
    let mut out = [0.0; 2];
    for c in 0..2 {
        let c0 = x0[c];
        let c1 = 0.5 * (x1[c] - xm1[c]);
        let c2 = xm1[c] - 2.5 * x0[c] + 2.0 * x1[c] - 0.5 * x2[c];
        let c3 = 0.5 * (x2[c] - xm1[c]) + 1.5 * (x0[c] - x1[c]);
        out[c] = ((c3 * t + c2) * t + c1) * t + c0;
    }
    out
}
