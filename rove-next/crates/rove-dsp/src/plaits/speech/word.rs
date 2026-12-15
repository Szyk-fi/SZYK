//! Prepared LPC word playback with caller-owned data, independent of host blocks.
//! No ROM assets or text-to-speech data are included.
use super::{
    decoder::{decode_word, Error as DecodeError},
    lpc::{Frame, Lpc},
};
use crate::stmlib::{blep, units::semitones_to_ratio};

pub const MAX_WORD_FRAMES: usize = 256;
pub const MAX_PHRASE_WORDS: usize = 16;
pub const MAX_GAP_FRAMES: u8 = 32;
pub const MAX_PHRASE_BYTES: usize = 2048;
const FRAME_SAMPLES: f32 = 200.0; // 25 ms at the nominal 8 kHz LPC clock.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Decode(DecodeError),
    Empty,
    TrailingData,
    PhraseFormat,
}

#[derive(Clone, Copy, Debug)]
pub struct Word {
    frames: [Frame; MAX_WORD_FRAMES],
    count: usize,
}

impl Word {
    /// Decode off the render path. Exactly one nonempty word is accepted.
    pub fn decode(data: &[u8]) -> Result<Self, Error> {
        let mut frames = [Frame::default(); MAX_WORD_FRAMES];
        let decoded = decode_word(data, &mut frames).map_err(Error::Decode)?;
        if decoded.frames == 0 {
            return Err(Error::Empty);
        }
        if decoded.bytes != data.len() {
            return Err(Error::TrailingData);
        }
        Ok(Self {
            frames,
            count: decoded.frames,
        })
    }

    /// Prepare a phrase as one bounded frame timeline. Packet: word count,
    /// followed by (trailing gap frames, little-endian u16 byte count, word).
    /// The final gap must be zero; each word has an independent LPC decoder.
    pub fn decode_phrase(data: &[u8]) -> Result<Self, Error> {
        if data.len() > MAX_PHRASE_BYTES {
            return Err(Error::PhraseFormat);
        }
        let (&words, mut rest) = data.split_first().ok_or(Error::Empty)?;
        if !(1..=MAX_PHRASE_WORDS).contains(&usize::from(words)) {
            return Err(Error::PhraseFormat);
        }
        let mut frames = [Frame::default(); MAX_WORD_FRAMES];
        let mut count = 0;
        for index in 0..words {
            let header: &[u8; 3] = rest
                .get(..3)
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or(Error::PhraseFormat)?;
            let [gap, low, high] = *header;
            if gap > MAX_GAP_FRAMES || (index + 1 == words && gap != 0) {
                return Err(Error::PhraseFormat);
            }
            let size = usize::from(u16::from_le_bytes([low, high]));
            let end = 3 + size;
            let word = rest.get(3..end).ok_or(Error::PhraseFormat)?;
            rest = rest.get(end..).ok_or(Error::PhraseFormat)?;
            let output = frames.get_mut(count..).ok_or(Error::PhraseFormat)?;
            let decoded = decode_word(word, output).map_err(Error::Decode)?;
            if decoded.frames == 0 {
                return Err(Error::Empty);
            }
            if decoded.bytes != size {
                return Err(Error::TrailingData);
            }
            count += decoded.frames + usize::from(gap);
            if count > MAX_WORD_FRAMES {
                return Err(Error::PhraseFormat);
            }
        }
        if !rest.is_empty() {
            return Err(Error::TrailingData);
        }
        Ok(Self { frames, count })
    }

    pub fn frames(&self) -> &[Frame] {
        self.frames.get(..self.count).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Controls {
    /// Pitch in semitones relative to the nominal 100 Hz LPC excitation.
    pub pitch: f32,
    /// Formant shift in semitones.
    pub formant: f32,
    /// Playback speed relative to the original 25 ms frames.
    pub speed: f32,
    /// Blend from monotone excitation to original frame pitch.
    pub prosody: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            formant: 0.0,
            speed: 1.0,
            prosody: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Player {
    rate: u32,
    word: Word,
    synth: Lpc,
    position: f32,
    phase: f32,
    sample: [f32; 2],
    next: [f32; 2],
    playing: bool,
}

impl Player {
    pub fn new(rate: u32, word: Word) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            word,
            synth: Lpc::default(),
            position: 0.0,
            phase: 0.0,
            sample: [0.0; 2],
            next: [0.0; 2],
            playing: false,
        })
    }

    /// Restart with deterministic excitation. No allocation or decoding.
    pub fn trigger(&mut self) {
        self.synth = Lpc::default();
        self.position = 0.0;
        self.phase = 0.0;
        self.sample = [0.0; 2];
        self.next = [0.0; 2];
        self.playing = true;
    }

    pub fn stop(&mut self) {
        self.playing = false;
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    fn step(&mut self, pitch: f32, prosody: f32, speed: f32) -> Option<[f32; 2]> {
        // Append an implicit silent frame and then drain the resampler.
        let index = self.position as usize;
        let silence = Frame::default();
        let a = self.word.frames().get(index).copied().unwrap_or(silence);
        let b = self
            .word
            .frames()
            .get(index + 1)
            .copied()
            .unwrap_or(silence);
        self.synth.play(a, b, self.position - index as f32)?;
        let (main, aux) = self.synth.tick(prosody, pitch)?;
        self.position += speed / FRAME_SAMPLES;
        Some([main, aux])
    }

    pub fn render(&mut self, controls: Controls, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        if out.len() != aux.len()
            || out.is_empty()
            || out.len() > 128
            || !(-48.0..=48.0).contains(&controls.pitch)
            || !(-18.0..=18.0).contains(&controls.formant)
            || !(0.25..=4.0).contains(&controls.speed)
            || !(0.0..=1.0).contains(&controls.prosody)
        {
            return None;
        }
        let ratio = semitones_to_ratio(controls.formant)?;
        let clock = (ratio * 8000.0 / self.rate as f32).min(1.0);
        let pitch = semitones_to_ratio(controls.pitch)? * 8000.0 / (clock * self.rate as f32);
        // Keep word duration independent of formant shift.
        let speed = controls.speed * 8000.0 / (clock * self.rate as f32);
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            if !self.playing {
                *main = 0.0;
                *secondary = 0.0;
                continue;
            }
            let mut current = self.next;
            self.next = [0.0; 2];
            self.phase += clock;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let t = (self.phase / clock).clamp(0.0, 1.0);
                let (a, b) = blep(t)?;
                let new = self.step(pitch, controls.prosody, speed)?;
                for (((now, next), sample), new) in current
                    .iter_mut()
                    .zip(&mut self.next)
                    .zip(&mut self.sample)
                    .zip(new)
                {
                    let delta = new - *sample;
                    *now += a * delta;
                    *next += b * delta;
                    *sample = new;
                }
            }
            for (next, sample) in self.next.iter_mut().zip(self.sample) {
                *next += sample;
            }
            // Fade the last silent frame's filter tail to an exact zero.
            let fade = (self.word.count as f32 + 1.0 - self.position).clamp(0.0, 1.0);
            let [l, r] = current;
            *main = l * fade;
            *secondary = r * fade;
            if fade == 0.0 {
                self.playing = false;
            }
        }
        Some(())
    }
}
