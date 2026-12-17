//! Native instrument cartridge adapter. Note-latched timbre, live gain.
use rove_dsp::{finite_sample, Ramp};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

mod catalog;
mod kernel;
mod tables;
pub use catalog::{InstrumentKind, Spec};
use kernel::Kernel;

impl InstrumentKind {
    fn one_shot(self) -> bool {
        matches!(
            self,
            Self::Shaker | Self::Membrane | Self::Metal | Self::Drip
        )
    }
}

pub struct Adapter {
    kind: InstrumentKind,
    kernel: Option<Kernel>,
    values: [f32; 3],
    gain: Ramp,
    level: Ramp,
    rate: u32,
    frequencies: [f32; 128],
    active: Option<(u8, u8)>,
    remaining: u32,
    seed: u32,
}

impl Adapter {
    pub fn new(kind: InstrumentKind) -> Self {
        let mut values = [0.0; 3];
        for (value, spec) in values.iter_mut().zip(kind.specs()) {
            *value = spec.default;
        }
        Self {
            kind,
            kernel: None,
            values,
            gain: Ramp::new(values[0]),
            level: Ramp::new(0.0),
            rate: 0,
            frequencies: [0.0; 128],
            active: None,
            remaining: 0,
            seed: 0x524f_5645,
        }
    }

    pub fn native_buffer_bytes(kind: InstrumentKind) -> u64 {
        (core::mem::size_of::<Self>() + Kernel::heap_bytes(kind)) as u64
    }

    fn release(&mut self) {
        self.remaining = 0;
        self.level.set(0.0, (self.rate / 50).max(1));
        self.active = None;
    }
}

impl Processor for Adapter {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let kernel = Kernel::new(self.kind, config.sample_rate, self.values)
            .ok_or(PrepareError::InvalidConfig)?;
        self.kernel = Some(kernel);
        self.rate = config.sample_rate;
        self.frequencies =
            core::array::from_fn(|key| (440.0 * 2.0_f64.powf((key as f64 - 69.0) / 12.0)) as f32);
        self.gain = Ramp::new(self.values[0]);
        self.level = Ramp::new(0.0);
        self.active = None;
        self.remaining = 0;
        self.seed = 0x524f_5645;
        Ok(())
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let Some(spec) = self.kind.specs().get(id as usize) else {
            return false;
        };
        if !(spec.min..=spec.max).contains(&value) {
            return false;
        }
        self.values[id as usize] = value;
        if id == 0 {
            self.gain.set(value, self.rate / 200);
        }
        true
    }

    fn note(&mut self, event: NoteEvent) -> bool {
        if self.rate == 0 || !event.valid() {
            return false;
        }
        match event {
            NoteEvent::On {
                channel,
                key,
                velocity,
            } => {
                let Some(kernel) = &mut self.kernel else {
                    return false;
                };
                let hz = self.frequencies[usize::from(key)];
                self.seed = self.seed.wrapping_add(1);
                if kernel
                    .start(self.kind, self.rate, hz, self.values, self.seed)
                    .is_none()
                {
                    return false;
                }
                self.active = Some((channel, key));
                self.remaining = if self.kind.one_shot() {
                    self.rate * 2
                } else {
                    0
                };
                self.level = Ramp::new(0.0);
                if self.kind.one_shot() {
                    // Preserve the initial modal impulse and velocity.
                    self.level = Ramp::new(f32::from(velocity) / 127.0);
                } else {
                    self.level
                        .set(f32::from(velocity) / 127.0, (self.rate / 200).max(1));
                }
            }
            NoteEvent::Off { channel, key } => {
                if !self.kind.one_shot() && self.active == Some((channel, key)) {
                    self.release();
                }
            }
            NoteEvent::AllNotesOff { channel } => {
                if self.active.is_some_and(|(active, _)| active == channel) {
                    self.release();
                }
            }
        }
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 {
            return;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.remaining > 0 {
                self.remaining -= 1;
                if self.remaining == 0 {
                    self.release();
                }
            }
            let level = self.level.tick() * self.gain.tick();
            if level == 0.0 && self.active.is_none() {
                continue;
            }
            if let Some(kernel) = &mut self.kernel {
                let [a, b] = kernel.tick();
                *l += finite_sample(a * level);
                *r += finite_sample(b * level);
            }
        }
    }
}
