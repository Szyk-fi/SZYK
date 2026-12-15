//! Sample-timestamped MIDI realtime clock observation (24 PPQN).
//! The caller owns the sample clock and physical MIDI transport.
pub const PPQN: u64 = 24;
const MIN_BPM: f64 = 20.0;
const MAX_BPM: f64 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    Clock,
    Start,
    Continue,
    Stop,
}

impl Message {
    pub fn from_midi(byte: u8) -> Option<Self> {
        match byte {
            0xf8 => Some(Self::Clock),
            0xfa => Some(Self::Start),
            0xfb => Some(Self::Continue),
            0xfc => Some(Self::Stop),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Status {
    pub running: bool,
    pub ticks: u64,
    pub beat: f64,
    pub bpm: Option<f64>,
    pub locked: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Clock {
    rate: u32,
    running: bool,
    ticks: u64,
    last_event: Option<u64>,
    last_clock: Option<u64>,
    period: Option<f64>,
    accepted: u8,
}

impl Clock {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            running: false,
            ticks: 0,
            last_event: None,
            last_clock: None,
            period: None,
            accepted: 0,
        })
    }

    /// Reject backward timestamps transactionally. Clock messages also track
    /// tempo when stopped, but only running clocks advance musical position.
    pub fn receive(&mut self, frame: u64, message: Message) -> bool {
        if self.last_event.is_some_and(|last| frame < last)
            || (message == Message::Clock && self.last_clock == Some(frame))
        {
            return false;
        }
        self.last_event = Some(frame);
        match message {
            Message::Start => {
                self.running = true;
                self.ticks = 0;
            }
            Message::Continue => self.running = true,
            Message::Stop => self.running = false,
            Message::Clock => {
                if let Some(last) = self.last_clock {
                    let delta = (frame - last) as f64;
                    let bpm = 60.0 * f64::from(self.rate) / (PPQN as f64 * delta);
                    if (MIN_BPM..=MAX_BPM).contains(&bpm) {
                        self.period = Some(self.period.map_or(delta, |p| p + (delta - p) * 0.25));
                        self.accepted = self.accepted.saturating_add(1);
                    } else {
                        self.period = None;
                        self.accepted = 0;
                    }
                }
                self.last_clock = Some(frame);
                if self.running {
                    self.ticks = self.ticks.saturating_add(1);
                }
            }
        }
        true
    }

    /// Clock loss is explicit: no extrapolated pulses or synthetic tempo.
    pub fn status(&self, frame: u64) -> Option<Status> {
        if self.last_event.is_some_and(|last| frame < last) {
            return None;
        }
        let fresh = self
            .last_clock
            .zip(self.period)
            .is_some_and(|(last, period)| {
                (frame - last) as f64 <= (period * 4.0).max(f64::from(self.rate) * 0.25)
            });
        let bpm = self
            .period
            .filter(|_| fresh)
            .map(|period| 60.0 * f64::from(self.rate) / (PPQN as f64 * period));
        Some(Status {
            running: self.running,
            ticks: self.ticks,
            beat: self.ticks as f64 / PPQN as f64,
            bpm,
            locked: fresh && self.accepted >= 3,
        })
    }
}
