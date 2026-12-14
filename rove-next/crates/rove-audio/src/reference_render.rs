//! Offline reference render. File I/O and allocations are control-side only.
use crate::{
    graph::{
        events::{ControlEvent, TimedEvent},
        BuildError, Graph, ParameterRoute,
    },
    output::OutputProtection,
    reference_synth::ReferenceSynth,
    BlockError,
};
use rove_bridge::ParameterEvent;
use rove_graph::Edge;
use rove_sdk::{midi::NoteEvent, AudioConfig};
use std::io::{self, Write};

#[derive(Debug)]
pub enum RenderError {
    InvalidConfig,
    Build(BuildError),
    Block(BlockError),
    RejectedEvent,
}

pub struct StereoRender {
    sample_rate: u32,
    left: Vec<f32>,
    right: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub peak: f32,
    pub rms: f64,
}

impl StereoRender {
    /// Construct a finite, equal-length offline stereo render.
    pub fn from_channels(
        sample_rate: u32,
        left: Vec<f32>,
        right: Vec<f32>,
    ) -> Result<Self, RenderError> {
        if !(8000..=192000).contains(&sample_rate)
            || left.len() != right.len()
            || !left.iter().chain(&right).all(|v| v.is_finite())
        {
            return Err(RenderError::InvalidConfig);
        }
        Ok(Self {
            sample_rate,
            left,
            right,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> (&[f32], &[f32]) {
        (&self.left, &self.right)
    }

    pub fn metrics(&self) -> Metrics {
        let samples = self.left.iter().chain(self.right.iter());
        let peak = samples.clone().fold(0.0_f32, |p, v| p.max(v.abs()));
        let sum: f64 = samples.map(|v| f64::from(*v).powi(2)).sum();
        Metrics {
            peak,
            rms: (sum / (self.left.len() * 2).max(1) as f64).sqrt(),
        }
    }

    /// Standard interleaved stereo PCM16 RIFF/WAVE. Only for offline use.
    pub fn write_wav(&self, mut out: impl Write) -> io::Result<()> {
        let bytes = u32::try_from(self.left.len())
            .ok()
            .and_then(|n| n.checked_mul(4))
            .filter(|&n| n <= u32::MAX - 36)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "render too long"))?;
        out.write_all(b"RIFF")?;
        out.write_all(&(36 + bytes).to_le_bytes())?;
        out.write_all(b"WAVEfmt ")?;
        out.write_all(&16_u32.to_le_bytes())?;
        out.write_all(&1_u16.to_le_bytes())?;
        out.write_all(&2_u16.to_le_bytes())?;
        out.write_all(&self.sample_rate.to_le_bytes())?;
        out.write_all(&(self.sample_rate * 4).to_le_bytes())?;
        out.write_all(&4_u16.to_le_bytes())?;
        out.write_all(&16_u16.to_le_bytes())?;
        out.write_all(b"data")?;
        out.write_all(&bytes.to_le_bytes())?;
        for (&l, &r) in self.left.iter().zip(&self.right) {
            for sample in [l, r] {
                let pcm = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                out.write_all(&pcm.to_le_bytes())?;
            }
        }
        Ok(())
    }
}

fn note(offset: usize, event: NoteEvent) -> TimedEvent {
    TimedEvent {
        offset,
        event: ControlEvent::Note { node: 0, event },
    }
}

fn on(offset: usize, key: u8, velocity: u8) -> TimedEvent {
    note(
        offset,
        NoteEvent::On {
            channel: 0,
            key,
            velocity,
        },
    )
}

/// Deterministic short chord and release tail through the actual graph SDK.
/// Fixture duration is one third of a second; all notes off at one fifth.
pub fn render_reference(sample_rate: u32, block: usize) -> Result<StereoRender, RenderError> {
    if !(8000..=192000).contains(&sample_rate) || !(1..=512).contains(&block) {
        return Err(RenderError::InvalidConfig);
    }
    let guard = OutputProtection::new(0.95).ok_or(RenderError::InvalidConfig)?;
    let mut graph = Graph::new(
        AudioConfig {
            sample_rate,
            max_frames: block,
        },
        vec![Box::new(ReferenceSynth::default()), Box::new(guard)],
        &[Edge {
            from: 0,
            to: 1,
            delayed: false,
        }],
        0,
        1,
    )
    .map_err(RenderError::Build)?;
    graph
        .configure_parameters(vec![ParameterRoute {
            node: 0,
            local_id: 0,
        }])
        .map_err(RenderError::Build)?;
    let rate = sample_rate as usize;
    let events = [
        on(0, 60, 110),
        on(rate / 16, 64, 100),
        on(rate / 8, 67, 120),
        TimedEvent {
            offset: rate / 6,
            event: ControlEvent::Parameter(ParameterEvent {
                slot: 0,
                value: 0.75,
            }),
        },
        note(rate / 5, NoteEvent::AllNotesOff { channel: 0 }),
    ];
    let mut left = vec![0.0; rate / 3];
    let mut right = left.clone();
    for (index, (l, r)) in left
        .chunks_mut(block)
        .zip(right.chunks_mut(block))
        .enumerate()
    {
        let start = index * block;
        let local: Vec<_> = events
            .iter()
            .filter(|e| (start..start + l.len()).contains(&e.offset))
            .map(|e| TimedEvent {
                offset: e.offset - start,
                event: e.event,
            })
            .collect();
        let report = graph
            .process_events(l, r, &local)
            .map_err(RenderError::Block)?;
        if report.rejected != 0 {
            return Err(RenderError::RejectedEvent);
        }
    }
    Ok(StereoRender {
        sample_rate,
        left,
        right,
    })
}
