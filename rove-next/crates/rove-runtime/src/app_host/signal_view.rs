//! Read-only views of what each app is hearing and making, for meters and
//! scopes in a UI. Written on the render thread into fixed buffers: no
//! allocation, no locks; a UI reads them between blocks.
use super::{Host, Id};

/// Mono samples kept per app: 1024 at 48 kHz is 21 ms, two cycles of a
/// 100 Hz bass note, so a scope can find a rising edge and show a steady
/// period of almost anything a pad plays.
pub const WAVE: usize = 1024;

pub(super) struct SignalView {
    /// The loudest sample reaching the app's audio input in the last block
    /// (its cables plus the live input), before the app processes it.
    input_peak: f32,
    wave: [f32; WAVE],
    /// Where the next sample goes; the oldest sample sits here too.
    head: usize,
}

impl Default for SignalView {
    fn default() -> Self {
        Self {
            input_peak: 0.0,
            wave: [0.0; WAVE],
            head: 0,
        }
    }
}

impl SignalView {
    pub(super) fn input(&mut self, left: &[f32], right: &[f32]) {
        self.input_peak = left.iter().chain(right).fold(0.0f32, |p, s| p.max(s.abs()));
    }

    pub(super) fn output(&mut self, left: f32, right: f32) {
        self.wave[self.head] = 0.5 * (left + right);
        self.head = (self.head + 1) % WAVE;
    }
}

impl Host {
    /// Peak level arriving at an app's input in the last block.
    pub fn input_peak(&self, id: Id) -> Option<f32> {
        self.instances.get(&id).map(|i| i.view.input_peak)
    }

    /// An app's last WAVE output samples (mono, what its cable carries and
    /// what it contributes before level/mute), oldest first.
    pub fn wave(&self, id: Id) -> Option<impl Iterator<Item = f32> + '_> {
        self.instances.get(&id).map(|i| {
            let (newer, older) = i.view.wave.split_at(i.view.head);
            older.iter().chain(newer).copied()
        })
    }
}
