//! Built-in waveform sample instruments; no file I/O or asset loading.
use super::{InstrumentKind, RICH, SINE};
use rove_dsp::granular::{
    cloud::{Cloud, Schedule, Timing},
    loop_player::LoopPlayer,
    GrainControl, Window,
};

const VOICES: usize = 8;

struct Grains {
    cloud: Cloud<'static, VOICES>,
    schedule: Schedule,
    first: bool,
}

pub(crate) struct SampleVoice {
    grains: Option<Grains>,
    loop_player: Option<LoopPlayer<'static>>,
}

impl SampleVoice {
    pub(super) fn new(
        kind: InstrumentKind,
        rate: u32,
        hz: f32,
        p: [f32; 3],
        seed: u32,
    ) -> Option<Self> {
        let [_, color, shape] = p;
        let source: &'static [f32] = if color < 0.5 { &SINE } else { &RICH };
        let increment = f64::from(hz) * source.len() as f64 / f64::from(rate);
        let (grains, loop_player) = match kind {
            InstrumentKind::GrainBank => {
                let duration = ((0.04 + 0.16 * shape) * rate as f32).round() as u32;
                let control =
                    GrainControl::new(0.0, increment.min(8.0), duration, 1.0, 0.0, Window::Hann)?;
                let timing = if color < 0.5 {
                    Timing::Regular
                } else {
                    Timing::Random
                };
                let schedule = Schedule::new(
                    control,
                    f64::from(12.0 + 28.0 * shape) / f64::from(rate),
                    timing,
                    f64::from(shape) * source.len() as f64,
                )?;
                (
                    Some(Grains {
                        cloud: Cloud::new(source, seed)?,
                        schedule,
                        first: true,
                    }),
                    None,
                )
            }
            InstrumentKind::LoopBank => {
                let fade = (shape * 8.0).round() as usize;
                let step =
                    (f64::from(hz) * (source.len() - fade) as f64 / f64::from(rate)).min(4.0);
                (None, Some(LoopPlayer::new(source, fade, step)?))
            }
            _ => return None,
        };
        Some(Self {
            grains,
            loop_player,
        })
    }

    pub(super) fn tick(&mut self) -> [f32; 2] {
        if let Some(grains) = &mut self.grains {
            let trigger = core::mem::take(&mut grains.first);
            grains.cloud.tick(grains.schedule, trigger)
        } else if let Some(engine) = &mut self.loop_player {
            [engine.tick(); 2]
        } else {
            [0.0; 2]
        }
    }
}
