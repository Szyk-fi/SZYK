//! Bounded audio-to-analysis transfer. Consumer work never runs in process.
use rove_dsp::{
    finite_sample,
    meter::{Meter, Reading},
};
use rove_sdk::{AudioConfig, PrepareError, Processor};
use rtrb::{Consumer, Producer, RingBuffer};

pub const WINDOW: usize = 256;

/// Consecutive samples and meter reading for one non-overlapping window.
/// Sequence starts at zero; gaps reveal dropped windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub sequence: u64,
    pub dropped: u64,
    pub sample_rate: u32,
    pub reading: Reading,
    pub left: [f32; WINDOW],
    pub right: [f32; WINDOW],
}

pub struct Tap {
    tx: Producer<Frame>,
    frame: Frame,
    meter: Meter,
    position: usize,
}

pub struct Receiver {
    rx: Consumer<Frame>,
}

pub fn channel(capacity: usize) -> Option<(Tap, Receiver)> {
    if !(1..=64).contains(&capacity) {
        return None;
    }
    let (tx, rx) = RingBuffer::new(capacity);
    Some((
        Tap {
            tx,
            frame: Frame {
                sequence: 0,
                dropped: 0,
                sample_rate: 0,
                reading: Reading::default(),
                left: [0.0; WINDOW],
                right: [0.0; WINDOW],
            },
            meter: Meter::default(),
            position: 0,
        },
        Receiver { rx },
    ))
}

impl Receiver {
    pub fn pop(&mut self) -> Option<Frame> {
        self.rx.pop().ok()
    }

    /// Discard intermediate display frames with explicitly bounded work.
    pub fn latest(&mut self, limit: usize) -> Option<Frame> {
        let mut last = None;
        for _ in 0..limit.min(64) {
            let Some(frame) = self.pop() else {
                break;
            };
            last = Some(frame);
        }
        last
    }
}

impl Processor for Tap {
    /// Prepare a new channel for each session. Existing queued frames are not
    /// cleared from this producer; stop and reclaim both endpoints off-thread.
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if config.sample_rate == 0 || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.frame.sample_rate = config.sample_rate;
        self.position = 0;
        self.meter = Meter::default();
        Ok(())
    }

    /// Transparent audio tap: sanitize only telemetry, not the audio planes.
    /// Full queue drops the newest window, never stalls audio.
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.frame.sample_rate == 0 {
            return;
        }
        for (&l, &r) in left.iter().zip(right.iter()) {
            self.meter.tick(l, r);
            self.frame.left[self.position] = finite_sample(l);
            self.frame.right[self.position] = finite_sample(r);
            self.position += 1;
            if self.position == WINDOW {
                self.frame.reading = self.meter.take();
                if self.tx.push(self.frame).is_err() {
                    self.frame.dropped = self.frame.dropped.saturating_add(1);
                }
                self.frame.sequence = self.frame.sequence.saturating_add(1);
                self.position = 0;
            }
        }
    }
}
