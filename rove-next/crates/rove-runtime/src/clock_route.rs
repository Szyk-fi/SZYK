//! Convert timestamped MIDI realtime messages into bounded host note gates.
//! The caller owns the route and supplies every contiguous rendered block.
use crate::app_host::{Error, Host, Id, TimedNote, MAX_TIMED_NOTES};
use rove_sdk::{midi::NoteEvent, TARGET};
use rove_transport::external_clock::{Clock, Message, Status};

/// Separate from legacy notes (0), performance bus (1), and Foundry (2).
pub const CHANNEL: u8 = 3;
pub const MAX_CLOCK_EVENTS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub offset: usize,
    pub message: Message,
}

#[derive(Clone, Copy, Debug)]
pub struct Route {
    clock: Clock,
    target: Id,
    key: u8,
    velocity: u8,
    division: u64,
    width: u64,
    frame: u64,
    off: Option<u64>,
}

const EMPTY: TimedNote = TimedNote {
    offset: 0,
    target: 0,
    note: NoteEvent::AllNotesOff { channel: CHANNEL },
};

pub struct Notes {
    items: [TimedNote; MAX_TIMED_NOTES],
    count: usize,
}

impl Notes {
    pub fn as_slice(&self) -> &[TimedNote] {
        &self.items[..self.count]
    }

    fn push(&mut self, note: TimedNote) -> Result<(), Error> {
        *self.items.get_mut(self.count).ok_or(Error::Capacity)? = note;
        self.count += 1;
        Ok(())
    }
}

impl Route {
    /// Division is MIDI clock pulses per trigger; 6 = sixteenth notes,
    /// 24 = quarter notes. Width is the MIDI gate length in samples.
    pub fn new(target: Id, key: u8, velocity: u8, division: u32, width: u32) -> Option<Self> {
        if key >= 128
            || !(1..=127).contains(&velocity)
            || !(1..=96).contains(&division)
            || !(1..=TARGET.sample_rate).contains(&width)
        {
            return None;
        }
        Some(Self {
            clock: Clock::new(TARGET.sample_rate)?,
            target,
            key,
            velocity,
            division: u64::from(division),
            width: u64::from(width),
            frame: 0,
            off: None,
        })
    }

    pub fn status(&self) -> Option<Status> {
        self.clock.status(self.frame)
    }

    fn release(&mut self, offset: usize, out: &mut Notes) -> Result<(), Error> {
        if self.off.take().is_some() {
            out.push(TimedNote {
                offset,
                target: self.target,
                note: NoteEvent::Off {
                    channel: CHANNEL,
                    key: self.key,
                },
            })?;
        }
        Ok(())
    }

    fn trigger(&mut self, frame: u64, offset: usize, out: &mut Notes) -> Result<(), Error> {
        self.release(offset, out)?;
        self.off = Some(frame.checked_add(self.width).ok_or(Error::InvalidBlock)?);
        out.push(TimedNote {
            offset,
            target: self.target,
            note: NoteEvent::On {
                channel: CHANNEL,
                key: self.key,
                velocity: self.velocity,
            },
        })
    }

    /// Validate and stage the entire block before committing route state.
    /// No allocations, synthetic pulses or unbounded pending event queues.
    pub fn schedule(&mut self, frames: usize, events: &[Event]) -> Result<Notes, Error> {
        if frames > TARGET.max_frames
            || events.len() > MAX_CLOCK_EVENTS
            || events.iter().any(|e| e.offset >= frames)
            || events.windows(2).any(|p| p[0].offset > p[1].offset)
        {
            return Err(Error::InvalidBlock);
        }
        let mut candidate = *self;
        let mut out = Notes {
            items: [EMPTY; MAX_TIMED_NOTES],
            count: 0,
        };
        let end = candidate
            .frame
            .checked_add(frames as u64)
            .ok_or(Error::InvalidBlock)?;
        let mut events = events.iter().peekable();
        for offset in 0..frames {
            let frame = candidate.frame + offset as u64;
            if candidate.off.is_some_and(|off| off <= frame) {
                candidate.release(offset, &mut out)?;
            }
            while let Some(event) = events.peek().filter(|e| e.offset == offset) {
                if !candidate.clock.receive(frame, event.message) {
                    return Err(Error::InvalidBlock);
                }
                match event.message {
                    Message::Start | Message::Stop => candidate.release(offset, &mut out)?,
                    Message::Clock => {
                        let status = candidate.clock.status(frame).ok_or(Error::InvalidBlock)?;
                        if status.running && (status.ticks - 1).is_multiple_of(candidate.division) {
                            candidate.trigger(frame, offset, &mut out)?;
                        }
                    }
                    Message::Continue => {}
                }
                let _ = events.next();
            }
        }
        candidate.frame = end;
        *self = candidate;
        Ok(out)
    }

    /// Render through the existing host, preserving every unrelated engine's
    /// block cadence. Route state is committed only on successful rendering.
    pub fn render(
        &mut self,
        host: &mut Host,
        left: &mut [f32],
        right: &mut [f32],
        events: &[Event],
    ) -> Result<(), Error> {
        if left.len() != right.len() || !host.performance_routes().any(|(id, _)| id == self.target)
        {
            return Err(Error::InvalidPerformance);
        }
        let mut candidate = *self;
        let notes = candidate.schedule(left.len(), events)?;
        host.render_with_notes(left, right, notes.as_slice())?;
        *self = candidate;
        Ok(())
    }

    /// Call before dropping a route while the destination is still running.
    pub fn clear(&mut self, host: &mut Host) -> Result<(), Error> {
        host.note(self.target, NoteEvent::AllNotesOff { channel: CHANNEL })?;
        self.off = None;
        let _ = self.clock.receive(self.frame, Message::Stop);
        Ok(())
    }
}
