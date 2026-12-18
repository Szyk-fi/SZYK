//! Scopes: the recent history of every modulator output, so a modulator
//! shows the shape it is making (a slope, an LFO, a random step) instead of
//! a number. Recorded on the render worker after each block, read into the
//! snapshot for the UI.
use crate::{BLOCK, SAMPLE_RATE};
use rove_runtime::app_host::{Host, Id};
use std::collections::VecDeque;

/// Points kept per output: enough to draw a smooth line across a module.
pub const POINTS: usize = 120;
/// Blocks between points. 8 blocks of 128 at 48 kHz is 21 ms, so a trace
/// spans 2.56 s: a slow LFO shows a cycle or two, a fast one still reads
/// as a band. A modulator's CV is block-rate anyway (the host applies the
/// last sample of each block), so one sample per block loses nothing that
/// reaches the controls; decimating to every 8th aliases only CV faster
/// than ~23 Hz, which the trace then shows as a band.
pub const EVERY: u32 = 8;

/// The trace's time span, for labels.
pub fn seconds() -> f32 {
    (POINTS as f32 * EVERY as f32 * BLOCK as f32) / SAMPLE_RATE as f32
}

#[derive(Default)]
pub struct Scopes {
    traces: Vec<Trace>,
    levels: Vec<Levels>,
    count: u32,
}

/// An app's input and output level over the same window: an effect's
/// repeats and tails show as bumps that outlast what went in.
struct Levels {
    id: Id,
    /// The loudest (input, output) since the last point.
    pending: (f32, f32),
    points: VecDeque<(f32, f32)>,
}

struct Trace {
    from: Id,
    output: &'static str,
    points: VecDeque<f32>,
}

impl Scopes {
    /// Call once per rendered block.
    pub fn record(&mut self, host: &Host) {
        self.count = self.count.wrapping_add(1);
        self.levels
            .retain(|l| host.instances().any(|i| i.0 == l.id));
        for (id, .., peak) in host.instances() {
            let input = host.input_peak(id).unwrap_or(0.0);
            let level = match self.levels.iter().position(|l| l.id == id) {
                Some(i) => &mut self.levels[i],
                None => {
                    self.levels.push(Levels {
                        id,
                        pending: (0.0, 0.0),
                        points: VecDeque::with_capacity(POINTS + 1),
                    });
                    self.levels.last_mut().expect("just pushed")
                }
            };
            level.pending = (level.pending.0.max(input), level.pending.1.max(peak));
            if self.count.is_multiple_of(EVERY) {
                level.points.push_back(level.pending);
                level.pending = (0.0, 0.0);
                if level.points.len() > POINTS {
                    level.points.pop_front();
                }
            }
        }
        if !self.count.is_multiple_of(EVERY) {
            return;
        }
        // Outputs of removed apps go; new ones start empty.
        self.traces
            .retain(|t| host.modulation_sources().any(|s| s == (t.from, t.output)));
        for (from, output) in host.modulation_sources() {
            let value = host.modulation_value(from, output).unwrap_or(0.0);
            let trace = match self
                .traces
                .iter_mut()
                .position(|t| t.from == from && t.output == output)
            {
                Some(i) => &mut self.traces[i],
                None => {
                    self.traces.push(Trace {
                        from,
                        output,
                        points: VecDeque::with_capacity(POINTS + 1),
                    });
                    self.traces.last_mut().expect("just pushed")
                }
            };
            trace.points.push_back(value.clamp(-1.0, 1.0));
            if trace.points.len() > POINTS {
                trace.points.pop_front();
            }
        }
    }

    /// An app's (input, output) peak history, oldest first.
    pub fn levels(&self, id: Id) -> Vec<(f32, f32)> {
        self.levels
            .iter()
            .find(|l| l.id == id)
            .map(|l| l.points.iter().copied().collect())
            .unwrap_or_default()
    }

    /// The trace of one output, oldest first (-1..1).
    pub fn trace(&self, from: Id, output: &str) -> Vec<f32> {
        self.traces
            .iter()
            .find(|t| t.from == from && t.output == output)
            .map(|t| t.points.iter().copied().collect())
            .unwrap_or_default()
    }
}
