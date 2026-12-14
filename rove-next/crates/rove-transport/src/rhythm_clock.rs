//! Sample-offset one-shot strike scheduler for Foundry rhythms.
//! No note ownership or routing: the eventual host must deliver these strikes.
use crate::{
    rhythm::{Context, Rhythm},
    sequencer::{Error, LANES, MAX_BLOCK, MAX_SWING_TICKS, STEP_TICKS, TICKS_PER_BEAT},
    Transport,
};

pub const CAPACITY: usize = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strike {
    pub offset: u32,
    pub lane: u8,
    pub velocity: u8,
    pub accent: bool,
}

pub struct Strikes {
    values: [Strike; CAPACITY],
    len: usize,
}

impl Default for Strikes {
    fn default() -> Self {
        Self {
            values: [Strike::default(); CAPACITY],
            len: 0,
        }
    }
}

impl Strikes {
    pub fn as_slice(&self) -> &[Strike] {
        &self.values[..self.len]
    }

    fn push(&mut self, value: Strike) -> Result<(), Error> {
        let slot = self.values.get_mut(self.len).ok_or(Error::Capacity)?;
        *slot = value;
        self.len += 1;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pattern {
    pub lanes: [Rhythm; LANES],
    pub context: Context,
    pub swing: u16,
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            lanes: [Rhythm::default(); LANES],
            context: Context::default(),
            swing: 0,
        }
    }
}

impl Pattern {
    pub fn valid(self) -> bool {
        self.context.valid()
            && self.swing <= MAX_SWING_TICKS
            && self.lanes.iter().all(|lane| lane.valid())
    }
}

#[derive(Clone, Copy, Default)]
struct Pending {
    ticks: [u64; 4],
    count: usize,
    next: usize,
    velocity: u8,
    accent: bool,
}

pub struct RhythmClock {
    clock: Transport,
    running: bool,
    pattern: Pattern,
    next_step: u64,
    pending: [Pending; LANES],
}

impl RhythmClock {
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
            pending: [Pending::default(); LANES],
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

    /// The current sample's normalized lane cycle, using the same musical
    /// position and dominant A/B length as the rhythm generator.
    pub fn lane_phase(&self, lane: usize) -> Option<f32> {
        let rhythm = self.pattern.lanes.get(lane)?;
        let length = rhythm.length(self.pattern.context.morph) as f64;
        Some(((self.clock.beat() * 4.0 % length) / length) as f32)
    }

    pub fn start(&mut self) {
        if !self.running {
            self.clock.reset();
            self.clock.set_running(true);
            self.running = true;
            self.next_step = 0;
            self.pending = [Pending::default(); LANES];
        }
    }

    /// Percussion strikes are one-shots; stop drops queued future strikes.
    pub fn stop(&mut self) {
        self.running = false;
        self.clock.set_running(false);
        self.pending = [Pending::default(); LANES];
    }

    pub fn set_bpm(&mut self, bpm: f64) -> Result<(), Error> {
        if !(20.0..=300.0).contains(&bpm) || !self.clock.set_bpm(bpm) {
            return Err(Error::InvalidConfig);
        }
        Ok(())
    }

    /// Live context changes apply to the next evaluated step, not queued ratchets.
    pub fn set_context(&mut self, context: Context) -> Result<(), Error> {
        if !context.valid() {
            return Err(Error::InvalidPattern);
        }
        self.pattern.context = context;
        Ok(())
    }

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

    fn tick_for(&self, step: u64) -> u64 {
        step.saturating_mul(STEP_TICKS)
            .saturating_add((step % 2) * u64::from(self.pattern.swing))
    }

    fn schedule(&mut self) -> Result<(), Error> {
        let start = self.tick_for(self.next_step);
        let width = self
            .tick_for(self.next_step.saturating_add(1))
            .saturating_sub(start);
        for (i, lane) in self.pattern.lanes.iter().enumerate() {
            let h = lane
                .step(self.pattern.context, i, self.next_step)
                .ok_or(Error::InvalidPattern)?;
            let p = &mut self.pending[i];
            *p = Pending::default();
            if h.hit && width > 0 {
                let delay = ((h.delay * width as f32) as u64).min(width - 1);
                let remaining = width - delay;
                p.count = usize::from(h.ratchet);
                p.velocity = ((h.vel * 127.0 + 0.5) as u8).clamp(1, 127);
                p.accent = h.accent;
                for (j, tick) in p.ticks.iter_mut().take(p.count).enumerate() {
                    *tick = start.saturating_add(delay + j as u64 * remaining / p.count as u64);
                }
            }
        }
        self.next_step = self.next_step.saturating_add(1);
        Ok(())
    }

    /// Events at the next block boundary belong to that block. At the maximum
    /// accepted rate of musical ticks, at most 12 step intervals plus a carried
    /// interval can intersect a block, each with <=32 strikes (<512).
    pub fn advance(&mut self, frames: u32, out: &mut Strikes) -> Result<(), Error> {
        out.len = 0;
        if frames > MAX_BLOCK {
            return Err(Error::InvalidBlock);
        }
        if !self.running {
            return Ok(());
        }
        for offset in 0..frames {
            let tick = (self.clock.beat() * TICKS_PER_BEAT as f64 + 1e-9) as u64;
            if self.tick_for(self.next_step) <= tick {
                self.schedule()?;
            }
            for (lane, p) in self.pending.iter_mut().enumerate() {
                while p.next < p.count && p.ticks[p.next] <= tick {
                    out.push(Strike {
                        offset,
                        lane: lane as u8,
                        velocity: p.velocity,
                        accent: p.accent,
                    })?;
                    p.next += 1;
                }
            }
            self.clock.advance(1);
        }
        Ok(())
    }
}
