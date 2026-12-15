//! MIDI realtime-driven note sequencer. Musical events are quantized to
//! incoming 24 PPQN pulses; no speculative pulses are generated.
use super::{Edge, Error, Event, Events, Pattern, Sequencer, MAX_BLOCK, TICKS_PER_BEAT};
use crate::external_clock::{Clock, Message, Status, PPQN};

pub const MAX_CLOCK_EVENTS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockEvent {
    pub offset: u32,
    pub message: Message,
}

#[derive(Clone, Copy)]
pub struct ExternalSequencer {
    sequencer: Sequencer,
    clock: Clock,
    rate: u32,
    frame: u64,
    last_pulse: Option<u64>,
    lost: bool,
}

impl ExternalSequencer {
    pub fn new(rate: u32, pattern: Pattern) -> Result<Self, Error> {
        Ok(Self {
            sequencer: Sequencer::new(rate, 120.0, pattern)?,
            clock: Clock::new(rate).ok_or(Error::InvalidConfig)?,
            rate,
            frame: 0,
            last_pulse: None,
            lost: false,
        })
    }

    pub fn status(&self) -> Option<Status> {
        self.clock.status(self.frame)
    }

    pub fn clock_lost(&self) -> bool {
        self.lost
    }

    /// Stop the transport immediately and return releases for held notes.
    pub fn stop(&mut self, out: &mut Events) -> Result<(), Error> {
        out.len = 0;
        self.release(0, out)?;
        let _ = self.clock.receive(self.frame, Message::Stop);
        self.sequencer.running = false;
        self.last_pulse = None;
        Ok(())
    }

    pub fn set_pattern(&mut self, pattern: Pattern) -> Result<(), Error> {
        self.sequencer.set_pattern(pattern)
    }

    fn release(&mut self, offset: u32, out: &mut Events) -> Result<(), Error> {
        for (lane, held) in self.sequencer.held.iter_mut().enumerate() {
            if let Some(note) = held.take() {
                out.push(Event {
                    offset,
                    lane: lane as u8,
                    key: note.key,
                    edge: Edge::Off,
                })?;
            }
        }
        Ok(())
    }

    fn receive(&mut self, frame: u64, event: ClockEvent, out: &mut Events) -> Result<(), Error> {
        if !self.clock.receive(frame, event.message) {
            return Err(Error::InvalidBlock);
        }
        match event.message {
            Message::Start => {
                self.release(event.offset, out)?;
                self.sequencer.stop(&mut Events::default())?;
                self.sequencer.start();
                self.last_pulse = Some(frame);
                self.lost = false;
            }
            Message::Continue => {
                self.sequencer.running = true;
                self.last_pulse = Some(frame);
                self.lost = false;
            }
            Message::Stop => {
                self.release(event.offset, out)?;
                self.sequencer.running = false;
                self.last_pulse = None;
            }
            Message::Clock => {
                let status = self.clock.status(frame).ok_or(Error::InvalidBlock)?;
                if status.running {
                    self.last_pulse = Some(frame);
                    let tick = status
                        .ticks
                        .saturating_sub(1)
                        .saturating_mul(TICKS_PER_BEAT / PPQN);
                    self.sequencer.at_tick(tick, event.offset, out)?;
                }
            }
        }
        Ok(())
    }

    /// Events belong to the half-open block interval. Invalid input or output
    /// overflow leaves the sequencer unchanged and clears the output.
    /// A one-second missing-clock watchdog releases all held notes and
    /// requires an explicit Start/Continue before resuming.
    pub fn advance(
        &mut self,
        frames: u32,
        events: &[ClockEvent],
        out: &mut Events,
    ) -> Result<(), Error> {
        out.len = 0;
        if frames > MAX_BLOCK
            || events.len() > MAX_CLOCK_EVENTS
            || events.iter().any(|e| e.offset >= frames)
            || events.windows(2).any(|p| p[0].offset > p[1].offset)
        {
            return Err(Error::InvalidBlock);
        }
        let mut next = *self;
        let end = next
            .frame
            .checked_add(u64::from(frames))
            .ok_or(Error::InvalidBlock)?;
        let mut staged = Events::default();
        let mut cursor = events.iter().peekable();
        for offset in 0..frames {
            let frame = next.frame + u64::from(offset);
            while let Some(event) = cursor.peek().filter(|e| e.offset == offset) {
                next.receive(frame, **event, &mut staged)?;
                let _ = cursor.next();
            }
            if next
                .last_pulse
                .is_some_and(|last| frame - last >= u64::from(next.rate))
            {
                next.release(offset, &mut staged)?;
                if !next.clock.receive(frame, Message::Stop) {
                    return Err(Error::InvalidBlock);
                }
                next.sequencer.running = false;
                next.last_pulse = None;
                next.lost = true;
            }
        }
        next.frame = end;
        *self = next;
        *out = staged;
        Ok(())
    }
}
