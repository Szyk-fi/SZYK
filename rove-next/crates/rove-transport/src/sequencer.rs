//! Allocation-free preview sequencer, independent of any UI or audio backend.
//! The caller delivers lane-tagged events at their sample offsets.
use crate::Transport;

pub const LANES: usize = 8;
pub const STEPS: usize = 16;
pub const TICKS_PER_BEAT: u64 = 960;
pub const STEP_TICKS: u64 = 240;
pub const MAX_GATE_TICKS: u16 = 120;
pub const MAX_SWING_TICKS: u16 = 120;
pub const MAX_BLOCK: u32 = 4096;
// At 300 BPM and 8 kHz, a 4096-frame block spans at most 2458
// ticks. Even with maximum swing, no more than 22 step boundaries
// and 8 carried note-offs fit. The tighter alternating swing bound
// is 12 step boundaries; 512 slots leave headroom for both edges.
pub const MAX_EVENTS: usize = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub velocity: u8,
    pub probability: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    pub key: u8,
    pub gate_ticks: u16,
    pub steps: [Step; STEPS],
}

impl Default for Lane {
    fn default() -> Self {
        Self {
            key: 60,
            gate_ticks: 120,
            steps: [Step::default(); STEPS],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub length: u8,
    pub swing_ticks: u16,
    pub seed: u64,
    pub lanes: [Lane; LANES],
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            length: 16,
            swing_ticks: 0,
            seed: 0,
            lanes: [Lane::default(); LANES],
        }
    }
}

impl Pattern {
    pub fn valid(&self) -> bool {
        (1..=STEPS as u8).contains(&self.length)
            && self.swing_ticks <= MAX_SWING_TICKS
            && self.lanes.iter().all(|lane| {
                lane.key <= 127
                    && (1..=MAX_GATE_TICKS).contains(&lane.gate_ticks)
                    && lane
                        .steps
                        .iter()
                        .all(|step| step.velocity <= 127 && step.probability <= 100)
            })
    }
}

/// Evenly distributed pulses with a right rotation in the active range.
/// Outside the selected length all steps are false.
pub fn euclidean(length: u8, pulses: u8, rotation: u8) -> Option<[bool; STEPS]> {
    if !(1..=STEPS as u8).contains(&length) || pulses > length || rotation >= length {
        return None;
    }
    let mut result = [false; STEPS];
    let length = usize::from(length);
    let pulses = usize::from(pulses);
    let rotation = usize::from(rotation);
    for index in 0..length {
        let shifted = (index + rotation) % length;
        result[shifted] = index * pulses % length < pulses;
    }
    Some(result)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    On(u8),
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub offset: u32,
    pub lane: u8,
    pub key: u8,
    pub edge: Edge,
}

const EMPTY: Event = Event {
    offset: 0,
    lane: 0,
    key: 0,
    edge: Edge::Off,
};

pub struct Events {
    values: [Event; MAX_EVENTS],
    len: usize,
}

impl Default for Events {
    fn default() -> Self {
        Self {
            values: [EMPTY; MAX_EVENTS],
            len: 0,
        }
    }
}

impl Events {
    pub fn as_slice(&self) -> &[Event] {
        &self.values[..self.len]
    }

    fn push(&mut self, value: Event) -> Result<(), Error> {
        let slot = self.values.get_mut(self.len).ok_or(Error::Capacity)?;
        *slot = value;
        self.len += 1;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidConfig,
    InvalidPattern,
    InvalidBlock,
    Running,
    Capacity,
}

#[derive(Clone, Copy)]
struct Held {
    key: u8,
    until: u64,
}

#[derive(Clone, Copy)]
pub struct Sequencer {
    clock: Transport,
    running: bool,
    pattern: Pattern,
    next_step: u64,
    held: [Option<Held>; LANES],
}

fn chance(seed: u64, step: u64, lane: usize, probability: u8) -> bool {
    if probability == 0 || probability == 100 {
        return probability == 100;
    }
    // A counter-based integer mix makes results independent of block size,
    // unrelated lane activity and how often the UI reads the transport.
    let mut x = seed
        ^ step.wrapping_mul(0x9e3779b97f4a7c15)
        ^ (lane as u64).wrapping_mul(0xd1b54a32d192ed03);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    (x ^ (x >> 31)) % 100 < u64::from(probability)
}

mod external;
pub use external::{ClockEvent, ExternalSequencer};

impl Sequencer {
    pub fn new(rate: u32, bpm: f64, pattern: Pattern) -> Result<Self, Error> {
        if !(8000..=192000).contains(&rate) || !(20.0..=300.0).contains(&bpm) {
            return Err(Error::InvalidConfig);
        }
        if !pattern.valid() {
            return Err(Error::InvalidPattern);
        }
        Ok(Self {
            clock: Transport::new(rate, bpm).ok_or(Error::InvalidConfig)?,
            running: false,
            pattern,
            next_step: 0,
            held: [None; LANES],
        })
    }

    pub fn frame(&self) -> u64 {
        self.clock.frame()
    }

    pub fn beat(&self) -> f64 {
        self.clock.beat()
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// The stopped pattern can be edited without leaving orphaned notes.
    pub fn set_pattern(&mut self, pattern: Pattern) -> Result<(), Error> {
        if self.running {
            return Err(Error::Running);
        }
        if !pattern.valid() {
            return Err(Error::InvalidPattern);
        }
        self.pattern = pattern;
        Ok(())
    }

    pub fn set_bpm(&mut self, bpm: f64) -> Result<(), Error> {
        if !(20.0..=300.0).contains(&bpm) || !self.clock.set_bpm(bpm) {
            return Err(Error::InvalidConfig);
        }
        Ok(())
    }

    /// Idempotent while running; a stopped transport starts from beat zero.
    pub fn start(&mut self) {
        if !self.running {
            self.clock.reset();
            self.next_step = 0;
            self.held = [None; LANES];
            self.clock.set_running(true);
            self.running = true;
        }
    }

    /// Stop immediately and return releases for all still-held lanes.
    /// The caller must deliver the returned events before restarting.
    pub fn stop(&mut self, out: &mut Events) -> Result<(), Error> {
        out.len = 0;
        self.clock.set_running(false);
        self.running = false;
        for (lane, held) in self.held.iter_mut().enumerate() {
            if let Some(note) = held.take() {
                out.push(Event {
                    offset: 0,
                    lane: lane as u8,
                    key: note.key,
                    edge: Edge::Off,
                })?;
            }
        }
        Ok(())
    }

    fn next_tick(&self) -> u64 {
        self.next_step
            .saturating_mul(STEP_TICKS)
            .saturating_add((self.next_step % 2) * u64::from(self.pattern.swing_ticks))
    }

    fn at_tick(&mut self, tick: u64, offset: u32, out: &mut Events) -> Result<(), Error> {
        for (lane, held) in self.held.iter_mut().enumerate() {
            if let Some(note) = *held {
                if note.until <= tick {
                    out.push(Event {
                        offset,
                        lane: lane as u8,
                        key: note.key,
                        edge: Edge::Off,
                    })?;
                    *held = None;
                }
            }
        }
        let scheduled = self.next_tick();
        if scheduled <= tick {
            let step = (self.next_step % u64::from(self.pattern.length)) as usize;
            for (lane, track) in self.pattern.lanes.iter().enumerate() {
                let value = track.steps[step];
                if value.velocity != 0
                    && chance(self.pattern.seed, self.next_step, lane, value.probability)
                {
                    out.push(Event {
                        offset,
                        lane: lane as u8,
                        key: track.key,
                        edge: Edge::On(value.velocity),
                    })?;
                    self.held[lane] = Some(Held {
                        key: track.key,
                        until: scheduled.saturating_add(u64::from(track.gate_ticks)),
                    });
                }
            }
            self.next_step = self.next_step.saturating_add(1);
        }
        Ok(())
    }

    /// The block's half-open interval is [frame, frame + frames).
    /// Events at the next block boundary belong to that next block.
    /// Off events precede on events at the same sample.
    pub fn advance(&mut self, frames: u32, out: &mut Events) -> Result<(), Error> {
        out.len = 0;
        if frames > MAX_BLOCK {
            return Err(Error::InvalidBlock);
        }
        if !self.running {
            return Ok(());
        }
        for offset in 0..frames {
            // Musical time is anchored by Transport; only nonnegative
            // values are cast. The tiny tolerance avoids rounding an
            // exact integer tick down at an exactly representable boundary.
            let tick = (self.clock.beat() * TICKS_PER_BEAT as f64 + 1e-9) as u64;
            self.at_tick(tick, offset, out)?;
            self.clock.advance(1);
        }
        Ok(())
    }
}
