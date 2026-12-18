//! Two-deck DJ player and mixer: each deck plays a loaded track into its
//! own channel (trim, three-band EQ, filter, fader), and a constant-power
//! crossfader blends the two. Tracks arrive by `Processor::load`, slot 0
//! for deck A and 1 for deck B.
pub mod analysis;
mod channel;
mod deck;
mod sync;

use channel::Channel;
pub use channel::{EQ_MAX_DB, EQ_MIN_DB};
pub use deck::{ChopMode, Deck, HOT_CUES, SLICES};
use rove_sdk::{media::Shared, AudioConfig, PrepareError, Processor};
use sync::Sync;

pub const DECKS: usize = 2;
/// Parameter ids: deck d's controls are `d * STRIDE + one of these`.
pub const STRIDE: u32 = 32;
pub const PLAY: u32 = 0;
/// 1 while the cue button is held, 0 on release.
pub const CUE: u32 = 1;
/// Tempo in percent, -50..50 (the UI picks the +-8/16/50 range).
pub const TEMPO: u32 = 2;
/// Jog bend, -1..1 while touched, 0 at rest.
pub const NUDGE: u32 = 3;
/// A command: jump to this point of the track, 0..1.
pub const SEEK: u32 = 4;
/// Commands: 1 = loop in, 2 = loop out, 3 = exit, 4 = reloop.
pub const LOOP: u32 = 5;
pub const TRIM: u32 = 6;
pub const LOW: u32 = 7;
pub const MID: u32 = 8;
pub const HIGH: u32 = 9;
/// -1 low-pass .. 0 off .. 1 high-pass.
pub const FILTER: u32 = 10;
pub const FADER: u32 = 11;
/// The grid from analysis: BPM at tempo 0 (0 clears) and the first
/// downbeat in seconds. Send ANCHOR before BPM.
pub const BPM: u32 = 12;
pub const ANCHOR: u32 = 13;
/// Commands: loop this many beats (1/32..64), jump this many (+-1..64).
pub const BEAT_LOOP: u32 = 14;
pub const BEAT_JUMP: u32 = 15;
/// 1 = follow the other deck's tempo and beat, 0 = off.
pub const SYNC: u32 = 16;
/// Beat chop commands: 1 cuts the four bars under the head into 16
/// one-beat slices, 0 clears them.
pub const CHOP: u32 = 17;
/// Pads: 1..16 presses that slice (cutting first if needed), 0 releases.
pub const SLICE: u32 = 18;
/// 0 trigger, 1 roll (repeat while held, slip back), 2 slip (play on, slip back).
pub const CHOP_MODE: u32 = 19;
/// Hot cue pads: 1..8 presses (store if empty, else jump), -1..-8 clears.
pub const HOT_CUE: u32 = 20;
/// Roll pads: hold a roll of this many beats (1/32..4), 0 releases.
pub const ROLL: u32 = 21;
/// -1 all A .. 1 all B.
pub const CROSSFADER: u32 = 64;
pub const MASTER: u32 = 65;

/// Reports for deck d are `d * STRIDE + one of these`.
pub const POSITION: u32 = 0;
pub const DURATION: u32 = 1;
pub const PLAYING: u32 = 2;
pub const CUE_POINT: u32 = 3;
pub const LOOPING: u32 = 4;
pub const PEAK: u32 = 5;
pub const LOADED: u32 = 6;
/// BPM as playing (tempo and nudge applied); absent without a grid.
pub const BPM_NOW: u32 = 7;
/// Beats since the anchor; absent without a grid.
pub const BEAT: u32 = 8;
pub const SYNCED: u32 = 9;
/// The tempo in percent as it is now (sync moves it).
pub const TEMPO_NOW: u32 = 10;
/// Running loop length in beats, 0 when not looping on the grid.
pub const LOOP_BEATS: u32 = 11;
/// Start of the chopped region in seconds; absent when nothing is cut.
pub const CHOP_START: u32 = 12;
/// The slice under the head (1..16), 0 outside the region.
pub const SLICE_NOW: u32 = 13;
/// The pad held now, 0 for none.
pub const SLICE_HELD: u32 = 14;
/// Hot cue n (1..8) in seconds at `HOT_CUE_AT + n - 1`; absent when empty.
pub const HOT_CUE_AT: u32 = 15;

pub struct Dj {
    decks: [Deck; DECKS],
    channels: [Channel; DECKS],
    crossfader: f32,
    master: f32,
    scratch: [[Vec<f32>; 2]; DECKS],
    sync: Sync,
}

impl Default for Dj {
    fn default() -> Self {
        let rate = rove_sdk::TARGET.sample_rate;
        Self {
            decks: std::array::from_fn(|_| Deck::new(rate)),
            channels: std::array::from_fn(|_| Channel::new(rate)),
            crossfader: 0.0,
            master: 1.0,
            scratch: std::array::from_fn(|_| [Vec::new(), Vec::new()]),
            sync: Sync::default(),
        }
    }
}

impl Dj {
    pub fn deck(&self, d: usize) -> Option<&Deck> {
        self.decks.get(d)
    }

    /// Constant-power crossfader gains for A and B.
    fn sides(&self) -> [f32; 2] {
        let angle = (self.crossfader + 1.0) * std::f32::consts::FRAC_PI_4;
        [angle.cos(), angle.sin()]
    }
}

impl Processor for Dj {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if config.sample_rate == 0 || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        for d in 0..DECKS {
            self.decks[d].set_output_rate(config.sample_rate);
            self.channels[d].set_rate(config.sample_rate);
            self.scratch[d] = [vec![0.0; config.max_frames], vec![0.0; config.max_frames]];
        }
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        let sides = self.sides();
        sync::follow(&mut self.decks, &self.sync);
        left.fill(0.0);
        right.fill(0.0);
        for (((deck, channel), [l, r]), side) in self
            .decks
            .iter_mut()
            .zip(&mut self.channels)
            .zip(&mut self.scratch)
            .zip(sides)
        {
            let m = n.min(l.len()).min(r.len());
            let (l, r) = (&mut l[..m], &mut r[..m]);
            l.fill(0.0);
            r.fill(0.0);
            deck.process(l, r);
            channel.process(l, r);
            let g = side * self.master;
            for ((out_l, out_r), (&a, &b)) in left
                .iter_mut()
                .zip(right.iter_mut())
                .zip(l.iter().zip(r.iter()))
            {
                *out_l += a * g;
                *out_r += b * g;
            }
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        match id {
            CROSSFADER if (-1.0..=1.0).contains(&value) => self.crossfader = value,
            MASTER if (0.0..=1.0).contains(&value) => self.master = value,
            _ => {
                let (d, control) = ((id / STRIDE) as usize, id % STRIDE);
                let (Some(deck), Some(channel)) = (self.decks.get_mut(d), self.channels.get_mut(d))
                else {
                    return false;
                };
                match control {
                    PLAY if value == 0.0 || value == 1.0 => {
                        deck.play(value == 1.0);
                        if value == 1.0 && self.sync.follower() == Some(d) {
                            sync::align(&mut self.decks, &self.sync);
                        }
                    }
                    BPM if value == 0.0 || (40.0..=250.0).contains(&value) => {
                        deck.set_bpm(f64::from(value));
                    }
                    ANCHOR if value >= 0.0 => {
                        let bpm = deck.bpm().unwrap_or(0.0);
                        deck.set_grid(bpm, f64::from(value));
                    }
                    BEAT_LOOP if (1.0 / 32.0..=64.0).contains(&value) => {
                        return deck.beat_loop(f64::from(value));
                    }
                    BEAT_JUMP if value != 0.0 && (-64.0..=64.0).contains(&value) => {
                        return deck.beat_jump(f64::from(value));
                    }
                    SYNC if value == 0.0 || value == 1.0 => {
                        self.sync.engage(d, value == 1.0);
                        if value == 0.0 {
                            deck.set_bias(0.0);
                        } else {
                            sync::align(&mut self.decks, &self.sync);
                        }
                    }
                    CHOP if value == 1.0 => return deck.chop_here(),
                    CHOP if value == 0.0 => deck.chop_clear(),
                    SLICE if value == 0.0 => deck.release_slice(),
                    SLICE if value.fract() == 0.0 && (1.0..=f32::from(SLICES)).contains(&value) => {
                        return deck.press_slice(value as u8);
                    }
                    HOT_CUE if value.fract() == 0.0 && value >= 1.0 => {
                        return deck.hot_cue(value as usize);
                    }
                    HOT_CUE if value.fract() == 0.0 && value <= -1.0 => {
                        return deck.clear_hot_cue((-value) as usize);
                    }
                    ROLL if value == 0.0 => deck.release_slice(),
                    ROLL if value > 0.0 => return deck.press_roll(f64::from(value)),
                    CHOP_MODE => deck.set_chop_mode(match value {
                        0.0 => ChopMode::Trigger,
                        1.0 => ChopMode::Roll,
                        2.0 => ChopMode::Slip,
                        _ => return false,
                    }),
                    CUE if value == 0.0 || value == 1.0 => deck.cue(value == 1.0),
                    TEMPO if (-50.0..=50.0).contains(&value) => {
                        deck.set_tempo(f64::from(value) / 100.0)
                    }
                    NUDGE if (-1.0..=1.0).contains(&value) => deck.set_nudge(f64::from(value)),
                    SEEK if (0.0..=1.0).contains(&value) => deck.seek(f64::from(value)),
                    LOOP => match value as u8 {
                        _ if value.fract() != 0.0 => return false,
                        1 => deck.loop_in(),
                        2 => deck.loop_out(),
                        3 => deck.loop_exit(),
                        4 => deck.reloop(),
                        _ => return false,
                    },
                    TRIM if (0.0..=2.0).contains(&value) => channel.trim = value,
                    LOW | MID | HIGH if (EQ_MIN_DB..=EQ_MAX_DB).contains(&value) => {
                        channel.set_eq((control - LOW) as usize, value);
                    }
                    FILTER if (-1.0..=1.0).contains(&value) => channel.set_filter(value),
                    FADER if (0.0..=1.0).contains(&value) => channel.fader = value,
                    _ => return false,
                }
            }
        }
        true
    }

    fn report(&self, id: u32) -> Option<f32> {
        let (d, what) = ((id / STRIDE) as usize, id % STRIDE);
        let deck = self.decks.get(d)?;
        let track = deck.track();
        Some(match what {
            POSITION => deck.seconds() as f32,
            DURATION => track.map_or(0.0, |t| t.seconds() as f32),
            PLAYING => f32::from(u8::from(deck.playing())),
            CUE_POINT => deck.cue_seconds() as f32,
            LOOPING => f32::from(u8::from(deck.looping())),
            PEAK => self.channels[d].peak,
            LOADED => f32::from(u8::from(track.is_some())),
            BPM_NOW => deck.bpm_now()? as f32,
            BEAT => deck.beat()? as f32,
            SYNCED => f32::from(u8::from(self.sync.on[d])),
            TEMPO_NOW => (deck.tempo() * 100.0) as f32,
            LOOP_BEATS => deck.loop_beats().unwrap_or(0.0) as f32,
            CHOP_START => deck.chop_seconds()? as f32,
            SLICE_NOW => f32::from(deck.slice_now()),
            SLICE_HELD => f32::from(deck.slice_held()),
            n if (HOT_CUE_AT..HOT_CUE_AT + HOT_CUES as u32).contains(&n) => {
                deck.hot_cue_seconds((n - HOT_CUE_AT) as usize + 1)? as f32
            }
            _ => return None,
        })
    }

    fn load(&mut self, slot: u32, track: Shared) -> Result<Option<Shared>, Shared> {
        match self.decks.get_mut(slot as usize) {
            Some(deck) => Ok(deck.load(track)),
            None => Err(track),
        }
    }
}
