//! SHADOW: a bass player and a drummer who listen to you.
//!
//! * `Follower` hears how you play, sample by sample: a fast and a slow envelope of the guitar. A strum is the fast
//!   one jumping well above the slow one (an onset); how far above the threshold that strum peaks is its strength,
//!   and the strengths of the last few strums make `intensity` (0..1): strum harder and it rises, play softly and it
//!   falls. When the fast envelope stays under the threshold the player has stopped, and the band stops after the
//!   set number of beats.
//! * `Bassist` plays the root of the chord `analysis.rs` hears, on the beat, in one of four figures (ROOT, ROOT-5TH,
//!   WALKING, OCTAVES), on the Analog Drums app's bass voice (`AcidVoice`: saw through a diode-ladder low-pass, with
//!   a sub) set up round and dark instead of acid. A walking line's last note is a chromatic approach to the root
//!   of the chord it is on: a follower cannot know the next chord before it is played.
//!
//! What it cannot do (also in docs/BUSKER.md): it follows chords and dynamics, not tempo (set that by tap, the
//! Tempo setting or the first loop); a chord is heard 0.2 to 0.35 s after it is struck, so a change on the beat is
//! usually followed on the next eighth; the threshold that decides "playing" is a level, so a loud room can keep
//! the band going (raise it with Sensitivity).

use crate::apps::analog_drums::bass::{AcidP, AcidVoice};

pub struct Follower {
    fast: f32,
    slow: f32,
    refractory: u32,
    peak_watch: u32,
    peak: f32,
    pub intensity: f32,
    /// Samples since the guitar was last above the threshold.
    pub quiet_for: u64,
    pub onsets: u32,
}

impl Follower {
    pub fn new() -> Follower {
        Follower { fast: 0.0, slow: 0.0, refractory: 0, peak_watch: 0, peak: 0.0, intensity: 0.0, quiet_for: u64::MAX / 2, onsets: 0 }
    }

    /// One sample. `thr` is the playing threshold (linear). Returns true on an onset (a strum or a picked note).
    #[inline]
    pub fn tick(&mut self, x: f32, thr: f32, sr: f32) -> bool {
        let a = x.abs();
        let att = 1.0 - (-1.0 / (0.001 * sr)).exp();
        let rel = 1.0 - (-1.0 / (0.06 * sr)).exp();
        self.fast += (a - self.fast) * if a > self.fast { att } else { rel };
        let slow_c = 1.0 - (-1.0 / (0.35 * sr)).exp();
        self.slow += (self.fast - self.slow) * slow_c;
        if self.fast > thr * 0.5 {
            self.quiet_for = 0;
        } else {
            self.quiet_for = self.quiet_for.saturating_add(1);
        }
        // the strength of the strum just found: the highest the fast envelope reaches in the next 30 ms
        if self.peak_watch > 0 {
            self.peak = self.peak.max(self.fast);
            self.peak_watch -= 1;
            if self.peak_watch == 0 {
                let db_over = 20.0 * (self.peak / thr.max(1e-6)).max(1e-6).log10();
                let s = (db_over / 30.0).clamp(0.0, 1.0);
                self.intensity += (s - self.intensity) * 0.35;
            }
        }
        if self.refractory > 0 {
            self.refractory -= 1;
            return false;
        }
        if self.fast > thr && self.fast > self.slow * 1.6 + thr * 0.25 {
            self.refractory = (0.08 * sr) as u32;
            self.peak_watch = (0.03 * sr) as u32;
            self.peak = self.fast;
            self.onsets = self.onsets.wrapping_add(1);
            return true;
        }
        false
    }

    pub fn playing(&self) -> bool {
        self.quiet_for == 0
    }

    /// The intensity sinks slowly while nothing is played, so a quiet restart is not met by the full band.
    pub fn sink(&mut self, frames: usize, sr: f32) {
        if self.quiet_for > (0.5 * sr) as u64 {
            self.intensity *= (-(frames as f32) / (4.0 * sr)).exp();
        }
    }
}

/// The threshold that counts as playing, from Sensitivity (0..100): -24 dBFS (deaf) to -60 dBFS (hears a whisper).
pub fn threshold(sens: f32) -> f32 {
    let db = -24.0 - 36.0 * (sens / 100.0).clamp(0.0, 1.0);
    10f32.powf(db / 20.0)
}

/// The bass register: E1 (28) up to D#2 (39), so every root sits in the bottom of a bass's range.
pub fn bass_root(pc: i32) -> i32 {
    28 + (pc - 4).rem_euclid(12)
}

/// The note the bass plays at eighth `e` (0..7) of the bar, for chord `chord` (`root * 4 + quality`) in figure
/// `style`, at intensity `inten`; `None` is a rest (the note before keeps sounding or has ended).
pub fn figure(style: usize, chord: i32, e: usize, inten: f32) -> Option<i32> {
    if chord < 0 {
        return None;
    }
    let root = bass_root(chord / 4);
    let minor = chord % 4 == 1 || chord % 4 == 3;
    let third = root + if minor { 3 } else { 4 };
    let fifth = if root + 7 > 40 { root - 5 } else { root + 7 };
    let busy = inten > 0.6;
    match style {
        // ROOT: beats one and three; every beat when you dig in
        0 => match e {
            0 | 4 => Some(root),
            2 | 6 if busy => Some(root),
            _ => None,
        },
        // ROOT-5TH: root on one, fifth on three, and the pickup eighth when busy
        1 => match e {
            0 => Some(root),
            4 => Some(fifth),
            7 if busy => Some(root),
            _ => None,
        },
        // WALKING: a note a beat: root, third, fifth, a semitone below the root
        2 => match e {
            0 => Some(root),
            2 => Some(third),
            4 => Some(fifth),
            6 => Some(root - 1),
            _ => None,
        },
        // OCTAVES: eighths between the root and its octave (quarters when soft)
        _ => {
            if !busy && e % 2 == 1 {
                None
            } else {
                Some(if e % 2 == 0 { root } else { root + 12 })
            }
        }
    }
}

/// The bass voice's settings: a round, dark finger-style sound from the acid voice (the sub oscillator for weight,
/// little resonance, a small envelope sweep, a long amplifier decay). `tone` 0..1 opens the filter.
pub fn bass_patch(tone: f32) -> AcidP {
    AcidP {
        tune_st: 0.0,
        cutoff: 0.18 + 0.4 * tone.clamp(0.0, 1.0),
        reso_k: 4.2 * 0.12,
        reso: 0.12,
        envmod: 0.25,
        decay_s: 0.35,
        accent: 0.25,
        square: false,
        acc_decay_s: 0.2,
        soft_s: 0.004,
        vca_s: 1.4,
        slide_s: 0.05,
        sweep: 1,
        muffler: 0.25,
        fm: 0.0,
        track: 0.4,
        overdrive: 0.08,
        dist: 0.0,
        sub: 0.55,
        send: 0.0,
        dly_beats: 0.5,
        dly_fb: 0.0,
        level: 0.8,
        pan: 0.0,
    }
}

pub struct Bassist {
    pub voice: AcidVoice,
    /// Samples until the note's gate closes.
    gate_left: u64,
    pub note: i32,
}

impl Bassist {
    pub fn new() -> Bassist {
        Bassist { voice: AcidVoice::new(), gate_left: 0, note: -1 }
    }

    pub fn play(&mut self, midi: i32, acc: bool, len: u64, p: &AcidP) {
        // a slide only when a walking line steps by a semitone or a tone into the next note while the last still sounds
        let legato = self.voice.gate_open() && (midi - self.note).abs() <= 2 && self.note >= 0;
        self.voice.note_on(midi as f32, acc, legato, p);
        self.gate_left = len;
        self.note = midi;
    }

    pub fn release(&mut self) {
        self.voice.gate_off();
        self.gate_left = 0;
        self.note = -1;
    }

    #[inline]
    pub fn tick(&mut self, p: &AcidP, sr: f32) -> f32 {
        if self.gate_left > 0 {
            self.gate_left -= 1;
            if self.gate_left == 0 {
                self.voice.gate_off();
            }
        }
        self.voice.tick(p, sr)
    }
}
