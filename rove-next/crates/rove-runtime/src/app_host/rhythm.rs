//! Single explicitly bound Foundry destination. The transport owns musical time.
use super::{Error, Host, Id, TimedStrike, MAX_PERCUSSION_STRIKES, TARGET};
use rove_audio::foundry::texture::{Cloud, Settings};
use rove_sdk::percussion::Strike;
use rove_transport::{
    rhythm::{Context, Gen, M_TEXTURE},
    rhythm_clock::{Pattern, RhythmClock, Strikes},
    rhythm_scene::{Scene, SCENE_BYTES},
    sequencer::LANES,
};
use std::fmt::Write as _;

const CHANNEL: u8 = 2;
const TEXTURE_BYTES: usize = LANES * 12;
const DEFAULT_TEXTURE: Settings = Settings {
    rate: 0.5,
    scatter: 0.3,
    swell: 0.0,
};
const EMPTY: TimedStrike = TimedStrike {
    offset: 0,
    strike: Strike {
        channel: CHANNEL,
        lane: 0,
        velocity: 1.0,
        semitones: 0.0,
        pan: 0.0,
    },
};

pub struct RhythmStatus {
    pub id: Id,
    pub scene: Scene,
    pub running: bool,
    pub frame: u64,
    pub beat: f64,
    pub overflow: bool,
}

pub(super) struct Binding {
    id: Id,
    scene: Scene,
    clock: RhythmClock,
    settings: [Settings; LANES],
    clouds: [Option<Cloud>; LANES],
    overflow: bool,
}

fn error(_: impl std::fmt::Debug) -> Error {
    Error::InvalidPerformance
}

pub fn starter_scene() -> Scene {
    let mut pattern = Pattern::default();
    for (i, lane) in pattern.lanes.iter_mut().enumerate() {
        let hits = [4, 2, 8, 3, 0, 0, 0, 0][i];
        lane.a = Gen {
            human: 0.0,
            ..Gen::new(16, hits, if i == 1 { 4 } else { 0 })
        };
        lane.b = Gen {
            human: 0.0,
            ..Gen::new(16, (hits + 2).min(16), 0)
        };
    }
    Scene {
        bpm: 120.0,
        pattern,
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn decode_hex<const N: usize>(text: &str) -> Result<[u8; N], Error> {
    if text.len() != N * 2 || !text.is_ascii() {
        return Err(Error::InvalidPerformance);
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(error)?;
    }
    Ok(bytes)
}

pub fn scene_hex(scene: Scene) -> Result<String, Error> {
    Ok(encode_hex(&scene.encode().map_err(error)?))
}

pub fn parse_scene(text: &str) -> Result<Scene, Error> {
    Scene::decode(&decode_hex::<SCENE_BYTES>(text)?).map_err(error)
}

impl Binding {
    fn new(id: Id, scene: Scene, settings: [Settings; LANES]) -> Result<Self, Error> {
        let clock =
            RhythmClock::new(TARGET.sample_rate, scene.bpm, scene.pattern).map_err(error)?;
        let mut binding = Self {
            id,
            scene,
            clock,
            settings,
            clouds: std::array::from_fn(|_| None),
            overflow: false,
        };
        binding.reset_clouds()?;
        Ok(binding)
    }

    fn reset_clouds(&mut self) -> Result<(), Error> {
        for (i, settings) in self.settings.iter().copied().enumerate() {
            let seed = self.scene.pattern.context.seed.wrapping_add(i as u32);
            let cloud =
                Cloud::new(settings, TARGET.sample_rate, seed).ok_or(Error::InvalidPerformance)?;
            self.clouds[i] = Some(cloud);
        }
        Ok(())
    }

    fn push(out: &mut [TimedStrike], count: &mut usize, event: TimedStrike) -> bool {
        if let Some(slot) = out.get_mut(*count) {
            *slot = event;
            *count += 1;
            true
        } else {
            false
        }
    }

    fn events(
        &mut self,
        frames: usize,
        audible: [bool; LANES],
        out: &mut [TimedStrike],
    ) -> Result<usize, Error> {
        let mut count = 0;
        let mut strikes = Strikes::default();
        for offset in 0..frames {
            if !self.clock.running() {
                break;
            }
            // Texture and rhythmic events share the same sample position.
            for (i, cloud) in self.clouds.iter_mut().enumerate() {
                if self.scene.pattern.lanes[i].mode != M_TEXTURE {
                    continue;
                }
                let phase = self.clock.lane_phase(i).ok_or(Error::InvalidPerformance)?;
                if let Some(hit) = cloud.as_mut().and_then(|c| c.tick(phase, audible[i], true)) {
                    if !Self::push(
                        out,
                        &mut count,
                        TimedStrike {
                            offset,
                            strike: Strike {
                                channel: CHANNEL,
                                lane: i as u8,
                                velocity: hit.velocity,
                                semitones: hit.semitones,
                                pan: hit.pan,
                            },
                        },
                    ) {
                        self.clock.stop();
                        self.overflow = true;
                        return Ok(0);
                    }
                }
            }
            self.clock.advance(1, &mut strikes).map_err(error)?;
            for hit in strikes.as_slice() {
                if !Self::push(
                    out,
                    &mut count,
                    TimedStrike {
                        offset,
                        strike: Strike {
                            channel: CHANNEL,
                            lane: hit.lane,
                            velocity: f32::from(hit.velocity) / 127.0,
                            semitones: 0.0,
                            pan: 0.0,
                        },
                    },
                ) {
                    self.clock.stop();
                    self.overflow = true;
                    return Ok(0);
                }
            }
        }
        Ok(count)
    }

    fn settings_hex(&self) -> String {
        let mut bytes = [0; TEXTURE_BYTES];
        for (chunk, s) in bytes.as_chunks_mut::<12>().0.iter_mut().zip(self.settings) {
            chunk[..4].copy_from_slice(&s.rate.to_le_bytes());
            chunk[4..8].copy_from_slice(&s.scatter.to_le_bytes());
            chunk[8..].copy_from_slice(&s.swell.to_le_bytes());
        }
        encode_hex(&bytes)
    }
}

impl Host {
    pub fn rhythm_targets(&self) -> impl Iterator<Item = Id> + '_ {
        self.instances
            .keys()
            .copied()
            .filter(|&id| self.accepts_percussion(id))
    }

    pub fn rhythm_bind(&mut self, id: Id, scene: Scene) -> Result<(), Error> {
        self.bind_rhythm(id, scene, [DEFAULT_TEXTURE; LANES])
    }

    fn bind_rhythm(
        &mut self,
        id: Id,
        scene: Scene,
        settings: [Settings; LANES],
    ) -> Result<(), Error> {
        if !self.accepts_percussion(id) || self.rhythm_status().is_some_and(|s| s.running) {
            return Err(Error::InvalidPerformance);
        }
        self.rhythm = Some(Binding::new(id, scene, settings)?);
        Ok(())
    }

    pub fn rhythm_clear(&mut self) {
        self.rhythm = None;
    }

    pub(super) fn invalidate_rhythm(&mut self, id: Id) {
        if self.rhythm.as_ref().is_some_and(|binding| binding.id == id) {
            self.rhythm_clear();
        }
    }

    pub fn rhythm_start(&mut self) -> Result<(), Error> {
        let binding = self.rhythm.as_mut().ok_or(Error::InvalidPerformance)?;
        if !binding.clock.running() {
            binding.reset_clouds()?;
            binding.overflow = false;
            binding.clock.start();
        }
        Ok(())
    }

    pub fn rhythm_stop(&mut self) {
        if let Some(binding) = &mut self.rhythm {
            binding.clock.stop();
        }
    }

    pub fn rhythm_bpm(&mut self, bpm: f64) -> Result<(), Error> {
        let binding = self.rhythm.as_mut().ok_or(Error::InvalidPerformance)?;
        binding.clock.set_bpm(bpm).map_err(error)?;
        binding.scene.bpm = bpm;
        Ok(())
    }

    pub fn rhythm_context(&mut self, context: Context) -> Result<(), Error> {
        let binding = self.rhythm.as_mut().ok_or(Error::InvalidPerformance)?;
        // Seed changes require stop so texture PRNG and rhythm seed agree.
        if binding.clock.running() && context.seed != binding.scene.pattern.context.seed {
            return Err(Error::InvalidPerformance);
        }
        binding.clock.set_context(context).map_err(error)?;
        binding.scene.pattern.context = context;
        Ok(())
    }

    pub fn rhythm_pattern(&mut self, pattern: Pattern) -> Result<(), Error> {
        let binding = self.rhythm.as_mut().ok_or(Error::InvalidPerformance)?;
        binding.clock.set_pattern(pattern).map_err(error)?;
        binding.scene.pattern = pattern;
        Ok(())
    }

    pub fn rhythm_texture(&mut self, lane: usize, settings: Settings) -> Result<(), Error> {
        let binding = self.rhythm.as_mut().ok_or(Error::InvalidPerformance)?;
        if binding.clock.running() || lane >= LANES {
            return Err(Error::InvalidPerformance);
        }
        Cloud::new(settings, TARGET.sample_rate, 0).ok_or(Error::InvalidPerformance)?;
        binding.settings[lane] = settings;
        Ok(())
    }

    pub fn rhythm_status(&self) -> Option<RhythmStatus> {
        let b = self.rhythm.as_ref()?;
        Some(RhythmStatus {
            id: b.id,
            scene: b.scene,
            running: b.clock.running(),
            frame: b.clock.frame(),
            beat: b.clock.beat(),
            overflow: b.overflow,
        })
    }

    pub fn rhythm_configuration(&self) -> Result<Option<(String, String)>, Error> {
        self.rhythm
            .as_ref()
            .map(|b| Ok((scene_hex(b.scene)?, b.settings_hex())))
            .transpose()
    }

    pub(super) fn rhythm_snapshot(&self) -> Result<Option<String>, Error> {
        self.rhythm
            .as_ref()
            .map(|b| {
                Ok(format!(
                    "rhythm {} {} {}",
                    b.id,
                    scene_hex(b.scene)?,
                    b.settings_hex()
                ))
            })
            .transpose()
    }

    pub(super) fn restore_rhythm(
        &mut self,
        id: Id,
        scene: &str,
        texture: &str,
    ) -> Result<(), Error> {
        let bytes = decode_hex::<TEXTURE_BYTES>(texture)?;
        let mut settings = [DEFAULT_TEXTURE; LANES];
        for (s, chunk) in settings.iter_mut().zip(bytes.as_chunks::<12>().0) {
            let read = |b: &[u8]| -> Result<f32, Error> {
                Ok(f32::from_le_bytes(b.try_into().map_err(error)?))
            };
            *s = Settings {
                rate: read(&chunk[..4])?,
                scatter: read(&chunk[4..8])?,
                swell: read(&chunk[8..])?,
            };
        }
        self.bind_rhythm(id, parse_scene(scene)?, settings)
    }

    pub(super) fn render_rhythm(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Result<(), Error> {
        if left.len() != right.len() || left.len() > TARGET.max_frames {
            left.fill(0.0);
            right.fill(0.0);
            return Err(Error::InvalidBlock);
        }
        let Some(mut binding) = self.rhythm.take() else {
            return self.render_inner(left, right, None);
        };
        if !binding.clock.running() {
            self.rhythm = Some(binding);
            return self.render_inner(left, right, None);
        }
        let Some(state) = self.state(binding.id) else {
            return Err(Error::UnknownInstance);
        };
        const MUTE: [&str; LANES] = [
            "l1_mute", "l2_mute", "l3_mute", "l4_mute", "l5_mute", "l6_mute", "l7_mute", "l8_mute",
        ];
        const SOLO: [&str; LANES] = [
            "l1_solo", "l2_solo", "l3_solo", "l4_solo", "l5_solo", "l6_solo", "l7_solo", "l8_solo",
        ];
        let solo = SOLO.iter().any(|key| state.get(key).unwrap_or(0.0) >= 0.5);
        let audible = std::array::from_fn(|i| {
            state.get(MUTE[i]).unwrap_or(0.0) < 0.5
                && (!solo || state.get(SOLO[i]).unwrap_or(0.0) >= 0.5)
        });
        let mut events = [EMPTY; MAX_PERCUSSION_STRIKES];
        let result = binding
            .events(left.len(), audible, &mut events)
            .and_then(|count| {
                self.render_with_percussion(left, right, binding.id, &events[..count])
            });
        if result.is_err() {
            binding.clock.stop();
        }
        self.rhythm = Some(binding);
        result
    }
}
