//! An arpeggiator for any instrument on the pads, on the session clock.
//!
//! It sits in the worker between the pads and the app: held keys go into
//! the arpeggiator instead of the app, and on every step of the clock it
//! sends the app one note. Steps fall on the studio clock's beat grid
//! (quarter, eighth, sixteenth or thirty-second notes), so an arpeggio is
//! in time with the clips and with every other arpeggio. Notes are sent
//! at the start of the block the step falls in: the worker applies note
//! events between blocks, so a step is late by at most one block
//! (128 frames, 2.7 ms at 48 kHz), the same for every step, so it does not
//! swing.
//!
//! HOLD latches: the notes keep cycling after you let go, and the next
//! chord you press (after letting go of all keys) replaces them.

/// Steps per beat for each rate: 1/4, 1/8, 1/16, 1/32 notes.
pub const RATES: [u64; 4] = [1, 2, 4, 8];
pub const RATE_NAMES: [&str; 4] = ["1/4", "1/8", "1/16", "1/32"];
pub const MODE_NAMES: [&str; 5] = ["UP", "DOWN", "UP DOWN", "RANDOM", "AS PLAYED"];
pub const MAX_OCTAVES: u8 = 3;
/// Keys the arpeggiator follows at once; a 17th press is ignored.
pub const MAX_KEYS: usize = 16;
const MAX_STEPS: usize = MAX_KEYS * MAX_OCTAVES as usize * 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub on: bool,
    /// Index into `RATES`.
    pub rate: u8,
    /// Index into `MODE_NAMES`.
    pub mode: u8,
    /// 1..=3 octaves.
    pub octaves: u8,
    /// How long each note sounds, as a part of its step: 0.05..=1.
    pub gate: f32,
    pub hold: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on: false,
            rate: 2,
            mode: 0,
            octaves: 1,
            gate: 0.5,
            hold: false,
        }
    }
}

impl Settings {
    pub fn valid(&self) -> bool {
        usize::from(self.rate) < RATES.len()
            && usize::from(self.mode) < MODE_NAMES.len()
            && (1..=MAX_OCTAVES).contains(&self.octaves)
            && self.gate.is_finite()
            && (0.05..=1.0).contains(&self.gate)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    On { key: u8, velocity: u8 },
    Off { key: u8 },
}

#[derive(Clone, Debug)]
pub struct Arp {
    settings: Settings,
    /// Keys in the order they were pressed, with their velocity.
    keys: Vec<(u8, u8)>,
    /// Keys a finger is on right now.
    pressed: Vec<u8>,
    step: usize,
    /// The note sounding and the frame its gate closes.
    sounding: Option<(u8, u64)>,
    seed: u32,
}

impl Default for Arp {
    fn default() -> Self {
        Self::new(Settings::default())
    }
}

impl Arp {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            keys: Vec::with_capacity(MAX_KEYS),
            pressed: Vec::with_capacity(MAX_KEYS),
            step: 0,
            sounding: None,
            seed: 0x9e37_79b9,
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// New settings. Letting go of HOLD drops the latched keys no finger
    /// is on any more.
    pub fn set(&mut self, settings: Settings) -> bool {
        if !settings.valid() {
            return false;
        }
        if self.settings.hold && !settings.hold {
            let pressed = &self.pressed;
            self.keys.retain(|k| pressed.contains(&k.0));
        }
        self.settings = settings;
        true
    }

    /// Keys the arpeggio cycles through, as pressed.
    pub fn keys(&self) -> impl Iterator<Item = u8> + '_ {
        self.keys.iter().map(|k| k.0)
    }

    pub fn press(&mut self, key: u8, velocity: u8) {
        if key >= 128 {
            return;
        }
        // A new chord after letting go replaces a latched one.
        if self.settings.hold && self.pressed.is_empty() {
            self.keys.clear();
            self.step = 0;
        }
        if !self.pressed.contains(&key) && self.pressed.len() < MAX_KEYS {
            self.pressed.push(key);
        }
        if let Some(k) = self.keys.iter_mut().find(|k| k.0 == key) {
            k.1 = velocity;
        } else if self.keys.len() < MAX_KEYS {
            if self.keys.is_empty() {
                self.step = 0;
            }
            self.keys.push((key, velocity));
        }
    }

    pub fn release(&mut self, key: u8) {
        self.pressed.retain(|&k| k != key);
        if !self.settings.hold {
            self.keys.retain(|k| k.0 != key);
        }
    }

    /// Lets go of everything; the sounding note, if any, to switch off.
    pub fn stop(&mut self) -> Option<Out> {
        self.keys.clear();
        self.pressed.clear();
        self.step = 0;
        self.sounding.take().map(|(key, _)| Out::Off { key })
    }

    /// Notes for the block of `len` frames starting at `start`, with a beat
    /// `beat` frames long.
    pub fn block(&mut self, start: u64, len: u64, beat: u64, out: &mut Vec<Out>) {
        let end = start + len;
        if let Some((key, off)) = self.sounding {
            if off < end {
                out.push(Out::Off { key });
                self.sounding = None;
            }
        }
        let step_len = (beat / RATES[usize::from(self.settings.rate)]).max(1);
        let next = start.div_ceil(step_len) * step_len;
        if next >= end {
            return;
        }
        if let Some((key, _)) = self.sounding.take() {
            out.push(Out::Off { key });
        }
        let mut steps = [(0u8, 0u8); MAX_STEPS];
        let n = self.sequence(&mut steps);
        if n == 0 {
            self.step = 0;
            return;
        }
        let at = if self.settings.mode == 3 {
            self.random() as usize % n
        } else {
            self.step % n
        };
        self.step = self.step.wrapping_add(1);
        let (key, velocity) = steps[at];
        out.push(Out::On { key, velocity });
        let gate = ((step_len as f32 * self.settings.gate) as u64).max(1);
        self.sounding = Some((key, next + gate));
    }

    /// The notes of one pass of the arpeggio, into `steps`; how many.
    fn sequence(&self, steps: &mut [(u8, u8); MAX_STEPS]) -> usize {
        let mut base = [(0u8, 0u8); MAX_KEYS];
        let count = self.keys.len().min(MAX_KEYS);
        base[..count].copy_from_slice(&self.keys[..count]);
        let base = &mut base[..count];
        if self.settings.mode != 4 {
            base.sort_unstable_by_key(|k| k.0);
        }
        let mut n = 0;
        for octave in 0..self.settings.octaves {
            for &(key, velocity) in base.iter() {
                let up = u16::from(key) + 12 * u16::from(octave);
                if up < 128 {
                    steps[n] = (up as u8, velocity);
                    n += 1;
                }
            }
        }
        match self.settings.mode {
            1 => steps[..n].reverse(),
            // Up then down, without playing the top and bottom twice.
            2 if n > 2 => {
                for i in (1..n - 1).rev() {
                    steps[n + (n - 2 - i)] = steps[i];
                }
                n = n * 2 - 2;
            }
            _ => {}
        }
        n
    }

    fn random(&mut self) -> u32 {
        // xorshift32: cheap, no allocation, good enough to pick a note.
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        x
    }
}
