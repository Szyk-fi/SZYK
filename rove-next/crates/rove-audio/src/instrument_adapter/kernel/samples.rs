//! Built-in waveform sample instruments; no file I/O or asset loading.
use super::{InstrumentKind, RICH, SINE};
use rove_dsp::granular::{
    cloud::{Cloud, Schedule, Timing},
    loop_player::LoopPlayer,
    GrainControl, Window,
};

const VOICES: usize = 8;

enum Engine {
    Grain { cloud: Cloud<'static, VOICES>, schedule: Schedule, first: bool },
    Loop(LoopPlayer<'static>),
}

pub(super) struct SampleVoice {
    engine: Engine,
}

impl SampleVoice {
    pub(super) fn new(kind: InstrumentKind, rate: u32, hz: f32, p: [f32; 3], seed: u32) -> Option<Self> {
        let [_, color, shape] = p;
        let source: &'static [f32] = if color < 0.5 { &SINE } else { &RICH };
        let increment = f64::from(hz) * source.len() as f64 / f64::from(rate);
        let engine = match kind {
            InstrumentKind::GrainBank => {
                let duration = ((0.04 + 0.16 * shape) * rate as f32).round() as u32;
                let control = GrainControl::new(
                    0.0, increment.min(8.0), duration, 1.0, 0.0, Window::Hann,
                )?;
                let timing = if color < 0.5 { Timing::Regular } else { Timing::Random };
                let schedule = Schedule::new(
                    control, f64::from(12.0 + 28.0 * shape) / f64::from(rate),
                    timing, f64::from(shape) * source.len() as f64,
                )?;
                Engine::Grain { cloud: Cloud::new(source, seed)?, schedule, first: true }
            }
            InstrumentKind::LoopBank => {
                let fade = (shape * 8.0).round() as usize;
                let step = (f64::from(hz) * (source.len() - fade) as f64 / f64::from(rate)).min(4.0);
                Engine::Loop(LoopPlayer::new(source, fade, step)?)
            }
            _ => return None,
        };
        Some(Self { engine })
    }

    pub(super) fn tick(&mut self) -> [f32; 2] {
        match &mut self.engine {
            Engine::Grain { cloud, schedule, first } => {
                let trigger = core::mem::take(first);
                cloud.tick(*schedule, trigger)
            }
            Engine::Loop(engine) => [engine.tick(); 2],
        }
    }
}
