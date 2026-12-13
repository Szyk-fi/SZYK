//! Fixed-capacity reference polyphony. No allocation, locks, or device I/O.

#[derive(Clone, Copy, Default)]
struct Voice {
    channel: u8,
    key: u8,
    age: u64,
    active: bool,
    held: bool,
    phase: f64,
    increment: f64,
    level: f32,
    target: f32,
    remaining: u32,
}

impl Voice {
    fn release(&mut self, frames: u32) {
        self.held = false;
        self.target = 0.0;
        self.remaining = frames;
        if frames == 0 {
            self.active = false;
            self.level = 0.0;
        }
    }

    fn tick(&mut self) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.remaining > 1 {
            self.level += (self.target - self.level) / self.remaining as f32;
            self.remaining -= 1;
        } else if self.remaining == 1 {
            self.level = self.target;
            self.remaining = 0;
        }
        if !self.held && self.remaining == 0 {
            self.active = false;
            return 0.0;
        }
        // Triangle oscillator, not band-limited. Reference implementation only.
        let sample = (1.0 - 4.0 * (self.phase - 0.5).abs()) as f32 * self.level;
        self.phase += self.increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        sample
    }
}

/// One voice per channel/key. Retrigger resets phase and attack. Stealing
/// prefers the oldest released voice, then the oldest held voice.
pub struct VoiceBank<const N: usize> {
    voices: [Voice; N],
    age: u64,
    attack: u32,
    release: u32,
}

impl<const N: usize> VoiceBank<N> {
    pub fn new(attack: u32, release: u32) -> Self {
        Self {
            voices: [Voice::default(); N],
            age: 0,
            attack,
            release,
        }
    }

    /// The caller supplies the frequency divided by sample rate.
    pub fn note_on(&mut self, channel: u8, key: u8, velocity: u8, increment: f64) -> bool {
        if channel >= 16
            || key >= 128
            || !(1..=127).contains(&velocity)
            || !(0.0..0.5).contains(&increment)
            || increment == 0.0
        {
            return false;
        }
        let selected = self
            .voices
            .iter()
            .position(|v| v.active && v.channel == channel && v.key == key)
            .or_else(|| self.voices.iter().position(|v| !v.active))
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| (v.held, v.age))
                    .map(|(index, _)| index)
            });
        let Some(voice) = selected.and_then(|i| self.voices.get_mut(i)) else {
            return false;
        };
        self.age = self.age.saturating_add(1);
        let target = f32::from(velocity) / 127.0;
        *voice = Voice {
            channel,
            key,
            age: self.age,
            active: true,
            held: true,
            phase: 0.0,
            increment,
            level: if self.attack == 0 { target } else { 0.0 },
            target,
            remaining: self.attack,
        };
        true
    }

    /// Valid note-offs are idempotent, including notes that were stolen.
    pub fn note_off(&mut self, channel: u8, key: u8) -> bool {
        if channel >= 16 || key >= 128 {
            return false;
        }
        for voice in &mut self.voices {
            if voice.held && voice.channel == channel && voice.key == key {
                voice.release(self.release);
            }
        }
        true
    }

    pub fn all_notes_off(&mut self, channel: u8) -> bool {
        if channel >= 16 {
            return false;
        }
        for voice in &mut self.voices {
            if voice.held && voice.channel == channel {
                voice.release(self.release);
            }
        }
        true
    }

    pub fn is_held(&self, channel: u8, key: u8) -> bool {
        self.voices
            .iter()
            .any(|v| v.held && v.channel == channel && v.key == key)
    }

    pub fn active_count(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    /// Normalized worst-case sum, independent of the number of active voices.
    pub fn tick(&mut self) -> f32 {
        let sum: f32 = self.voices.iter_mut().map(Voice::tick).sum();
        crate::finite_sample(sum / N.max(1) as f32)
    }
}
