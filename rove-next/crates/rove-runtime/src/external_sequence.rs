//! Bind the external note sequencer to explicit host destinations.
//! One reserved MIDI channel per lane preserves duplicate pitches.
use crate::app_host::{Error, Host, Id, TimedNote, MAX_TIMED_NOTES};
use rove_sdk::{midi::NoteEvent, TARGET};
use rove_transport::{
    external_clock::Status,
    sequencer::{ClockEvent, Edge, Events, ExternalSequencer, Pattern, LANES},
};

pub const FIRST_CHANNEL: u8 = 4;
const EMPTY: TimedNote = TimedNote {
    offset: 0,
    target: 0,
    note: NoteEvent::AllNotesOff {
        channel: FIRST_CHANNEL,
    },
};

pub struct Route {
    sequencer: ExternalSequencer,
    targets: [Option<Id>; LANES],
}

impl Route {
    pub fn new(pattern: Pattern, targets: [Option<Id>; LANES]) -> Result<Self, Error> {
        if targets.iter().all(Option::is_none) {
            return Err(Error::InvalidPerformance);
        }
        let sequencer = ExternalSequencer::new(TARGET.sample_rate, pattern)
            .map_err(|_| Error::InvalidPerformance)?;
        Ok(Self { sequencer, targets })
    }

    pub fn status(&self) -> Option<Status> {
        self.sequencer.status()
    }

    pub fn clock_lost(&self) -> bool {
        self.sequencer.clock_lost()
    }

    /// The caller must pass every contiguous block, including empty input
    /// blocks, so the clock-loss watchdog can release held notes.
    pub fn render(
        &mut self,
        host: &mut Host,
        left: &mut [f32],
        right: &mut [f32],
        clock: &[ClockEvent],
    ) -> Result<(), Error> {
        if left.len() != right.len() || left.len() > TARGET.max_frames {
            return Err(Error::InvalidBlock);
        }
        if self
            .targets
            .iter()
            .flatten()
            .any(|target| !host.performance_routes().any(|(id, _)| id == *target))
        {
            return Err(Error::InvalidPerformance);
        }
        let mut next = self.sequencer;
        let mut events = Events::default();
        next.advance(left.len() as u32, clock, &mut events)
            .map_err(|_| Error::InvalidBlock)?;
        let mut notes = [EMPTY; MAX_TIMED_NOTES];
        let mut count = 0;
        for event in events.as_slice() {
            let Some(target) = self.targets.get(usize::from(event.lane)).copied().flatten() else {
                continue;
            };
            let channel = FIRST_CHANNEL + event.lane;
            let note = match event.edge {
                Edge::On(velocity) => NoteEvent::On {
                    channel,
                    key: event.key,
                    velocity,
                },
                Edge::Off => NoteEvent::Off {
                    channel,
                    key: event.key,
                },
            };
            *notes.get_mut(count).ok_or(Error::Capacity)? = TimedNote {
                offset: event.offset as usize,
                target,
                note,
            };
            count += 1;
        }
        host.render_with_notes(left, right, &notes[..count])?;
        self.sequencer = next;
        Ok(())
    }

    /// Before dropping or replacing the route, release only owned channels.
    /// Continue rendering through the host to allow envelope tails to decay.
    pub fn clear(&mut self, host: &mut Host) -> Result<(), Error> {
        let mut failure = None;
        for (lane, target) in self.targets.iter().enumerate() {
            if let Some(id) = target {
                if let Err(e) = host.note(
                    *id,
                    NoteEvent::AllNotesOff {
                        channel: FIRST_CHANNEL + lane as u8,
                    },
                ) {
                    failure = Some(e);
                }
            }
        }
        self.sequencer
            .stop(&mut Events::default())
            .map_err(|_| Error::InvalidBlock)?;
        failure.map_or(Ok(()), Err)
    }
}
