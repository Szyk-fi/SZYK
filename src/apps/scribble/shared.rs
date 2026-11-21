//! The link between the screen thread and the audio thread: atomics, and one slot for the sound on the platter that
//! the audio thread only ever tries to open (it never waits).

use super::model::*;
use super::sounds::Sound;
use crate::apps::voice_kit::Table;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// What the audio thread tells the screen. Every one of these comes from the running engine.
pub struct Out {
    /// Where the platter's sound is being read, 0..1 of its length.
    pub pos: AtomicF32,
    /// How fast it is being read: 1 = its own pitch, negative = backwards.
    pub rate: AtomicF32,
    /// The level of what the app puts out (a decaying peak).
    pub peak: AtomicF32,
    /// How much of the platter the crossfader lets through, 0..1.
    pub fader: AtomicF32,
    /// REEL: how far the read head is behind the present, in beats.
    pub reel_behind: AtomicF32,
    /// CRANK: the step at the comb, and how many pins have been plucked since the app was made.
    pub crank_step: AtomicU32,
    pub crank_plucks: AtomicU32,
    /// BOW: the level of the bowed sound (a decaying peak).
    pub bow_amp: AtomicF32,
    /// STEP: the step at the playhead, and how many notes have been played since the app was made.
    pub step_now: AtomicU32,
    pub step_notes: AtomicU32,
    /// JUGGLE: where each deck is (0..1 of the sound), which one sounds, a switch is waiting for its beat, how many
    /// switches there have been, and the platter angle (0..TAU) at which the held deck is on a bar line.
    pub jug_pos: [AtomicF32; 2],
    pub jug_sounding: AtomicU32,
    pub jug_pending: AtomicBool,
    pub jug_switches: AtomicU32,
    pub jug_zero: AtomicF32,
    /// FLIP: where the dig is (0..1 of the sound), the platter angle at which it is at the start of the sound, the
    /// pads whose chops sound (a bit each), and how many chops have been played.
    pub flip_pos: AtomicF32,
    pub flip_zero: AtomicF32,
    pub flip_on: AtomicU32,
    pub flip_plays: AtomicU32,
    /// ROLL: how many hits have been played, the pads that are rolling (a bit each), and the loudness (0..1) and
    /// pitch (semitones) of the last hit.
    pub roll_hits: AtomicU32,
    pub roll_on: AtomicU32,
    pub roll_gain: AtomicF32,
    pub roll_semis: AtomicF32,
    /// RISER: how far the build is wound as it is heard (0..1), how many drops there have been, and the snare
    /// roll's rate (0..3: quarters to thirty-seconds).
    pub riser_wind: AtomicF32,
    pub riser_drops: AtomicU32,
    pub riser_rate: AtomicU32,
    /// PHASE, for each copy: the step it is on, how many notes it has played, and where it is in the sequence (0..1).
    pub phase_step: [AtomicU32; 2],
    pub phase_notes: [AtomicU32; 2],
    pub phase_at: [AtomicF32; 2],
}

pub struct Shared {
    pub t: Table<NP>,
    /// False while nothing owns the performance: the pads and hands do nothing.
    pub armed: AtomicBool,
    pub panic: AtomicU32,
    /// The two depth sensors, 0 (no hand) .. 1.
    pub hands: [AtomicF32; 2],
    /// A hand is on the platter (or a finger is turning the disc on the screen).
    pub touched: AtomicBool,
    /// The eight pads of the two top rows: held now, and how many times each has gone down.
    pub pads: [AtomicBool; 8],
    pub hits: [AtomicU32; 8],
    /// The sound for the platter, waiting for the audio thread to take it; `sound_gen` counts the ones put in and
    /// `sound_ack` is the last one the audio thread took.
    pub sound: Mutex<Option<Arc<Sound>>>,
    pub sound_gen: AtomicU32,
    pub sound_ack: AtomicU32,
    // --- SCRATCH
    /// The four cue points, 0..1 of the sound (-1: not set).
    pub cues: [AtomicF32; 4],
    /// Jump to a cue: `count << 8 | cue`.
    pub cue_jump: AtomicU32,
    pub cut: AtomicBool,
    pub slip: AtomicBool,
    /// The speed the motor is asked to hold, as a ratio of 33 1/3 rpm (signed; 0: stopped, braked or FREE). SLIP
    /// uses it to know where the sound would be had the hand not held it.
    pub nominal: AtomicF32,
    // --- REEL
    /// The AudioBus source REEL hears (`NO_SOURCE`: none).
    pub listen: AtomicUsize,
    /// Counts presses of LIVE.
    pub reel_live: AtomicU32,
    pub reel_mute: AtomicBool,
    /// The level of what came in over the last eight beats, a ring of bars; `reel_bin_head` is the newest.
    pub reel_bins: [AtomicF32; super::modes::reel::BINS],
    pub reel_bin_head: AtomicU32,
    // --- CRANK
    /// The pins: one word of 32 steps for each of the eight rings.
    pub crank_pins: [AtomicU32; 8],
    pub crank_hold: AtomicBool,
    // --- BOW
    /// The note under the bow (MIDI), or -1 with the bow off the string.
    pub bow_note: AtomicI32,
    pub bow_mute: AtomicBool,
    // --- GRAIN
    /// The eight spots, 0..1 of the sound (-1: not set), and the one whose pad is held (-1: none).
    pub spots: [AtomicF32; 8],
    pub grain_spot: AtomicI32,
    pub grain_hold: AtomicBool,
    pub grain_rev: AtomicBool,
    pub grain_oct: AtomicBool,
    pub grain_wide: AtomicBool,
    /// Where each sounding grain is reading, 0..1 of the sound (-1: that grain is not sounding).
    pub grain_at: [AtomicF32; super::modes::grain::GRAINS],
    // --- STEP
    /// The notes on each step: one bit for each of the eight pads.
    pub step_cells: [AtomicU8; 32],
    pub step_mute: AtomicBool,
    // --- DIAL
    /// The eight wheels, 0..1.
    pub dials: [AtomicF32; 8],
    // --- JUGGLE
    /// Three cue points for deck A, then three for deck B, 0..1 of the sound (-1: not set).
    pub jug_cues: [AtomicF32; 6],
    /// Send a deck to a cue: `count << 8 | deck << 2 | cue`. And counts of SWITCH and RESET.
    pub jug_jump: AtomicU32,
    pub jug_switch: AtomicU32,
    pub jug_reset: AtomicU32,
    pub jug_cut: AtomicBool,
    pub jug_snap: AtomicBool,
    // --- FLIP
    /// Each pad's place, 0..1 of the sound (-1: none), its pitch in semitones, and a count of the times it was played.
    pub flip_pins: [AtomicF32; 8],
    pub flip_pitch: [AtomicI32; 8],
    pub flip_fire: [AtomicU32; 8],
    pub flip_hold: AtomicBool,
    pub flip_choke: AtomicBool,
    // --- ROLL
    /// The pads whose rolls are latched on (a bit each).
    pub roll_latch: AtomicU32,
    pub roll_mute: AtomicBool,
    pub roll_full: AtomicBool,
    pub roll_down: AtomicBool,
    // --- RISER
    /// The platter angle that is "not wound" (the bits of an f64; not a number until the mode has been on screen).
    pub riser_zero: AtomicU64,
    /// Drop on the next bar line (the audio thread clears it as it drops).
    pub riser_arm: AtomicBool,
    /// Counts: the platter is back where it started, CANCEL, IMPACT.
    pub riser_rewind: AtomicU32,
    pub riser_cancel: AtomicU32,
    pub riser_hit: AtomicU32,
    /// FILTER, NOISE, ROLL and PITCH are in.
    pub riser_on: [AtomicBool; 4],
    // --- PHASE
    /// The own sequence: for each step 0 (a rest) or a pad's number, 1 to 8.
    pub phase_seq: [AtomicU8; 16],
    /// The platter angle that is "no offset" (the bits of an f64; not a number until the mode has been on screen).
    pub phase_zero: AtomicU64,
    pub out: Out,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            t: Table::new(&DEFS),
            armed: AtomicBool::new(true),
            panic: AtomicU32::new(0),
            hands: std::array::from_fn(|_| AtomicF32::new(0.0)),
            touched: AtomicBool::new(false),
            pads: std::array::from_fn(|_| AtomicBool::new(false)),
            hits: std::array::from_fn(|_| AtomicU32::new(0)),
            sound: Mutex::new(None),
            sound_gen: AtomicU32::new(0),
            sound_ack: AtomicU32::new(0),
            cues: std::array::from_fn(|k| AtomicF32::new(if k == 0 { 0.0 } else { -1.0 })),
            cue_jump: AtomicU32::new(0),
            cut: AtomicBool::new(false),
            slip: AtomicBool::new(false),
            nominal: AtomicF32::new(0.0),
            listen: AtomicUsize::new(crate::audio_bus::NO_SOURCE),
            reel_live: AtomicU32::new(0),
            reel_mute: AtomicBool::new(false),
            reel_bins: std::array::from_fn(|_| AtomicF32::new(0.0)),
            reel_bin_head: AtomicU32::new(0),
            crank_pins: std::array::from_fn(|_| AtomicU32::new(0)),
            crank_hold: AtomicBool::new(false),
            bow_note: AtomicI32::new(-1),
            bow_mute: AtomicBool::new(false),
            spots: std::array::from_fn(|_| AtomicF32::new(-1.0)),
            grain_spot: AtomicI32::new(-1),
            grain_hold: AtomicBool::new(false),
            grain_rev: AtomicBool::new(false),
            grain_oct: AtomicBool::new(false),
            grain_wide: AtomicBool::new(false),
            grain_at: std::array::from_fn(|_| AtomicF32::new(-1.0)),
            step_cells: std::array::from_fn(|_| AtomicU8::new(0)),
            step_mute: AtomicBool::new(false),
            dials: std::array::from_fn(|_| AtomicF32::new(0.5)),
            jug_cues: std::array::from_fn(|k| AtomicF32::new(if k % 3 == 0 { 0.0 } else { -1.0 })),
            jug_jump: AtomicU32::new(0),
            jug_switch: AtomicU32::new(0),
            jug_reset: AtomicU32::new(0),
            jug_cut: AtomicBool::new(false),
            jug_snap: AtomicBool::new(false),
            flip_pins: std::array::from_fn(|_| AtomicF32::new(-1.0)),
            flip_pitch: std::array::from_fn(|_| AtomicI32::new(0)),
            flip_fire: std::array::from_fn(|_| AtomicU32::new(0)),
            flip_hold: AtomicBool::new(false),
            flip_choke: AtomicBool::new(false),
            roll_latch: AtomicU32::new(0),
            roll_mute: AtomicBool::new(false),
            roll_full: AtomicBool::new(false),
            roll_down: AtomicBool::new(false),
            riser_zero: AtomicU64::new(f64::NAN.to_bits()),
            riser_arm: AtomicBool::new(false),
            riser_rewind: AtomicU32::new(0),
            riser_cancel: AtomicU32::new(0),
            riser_hit: AtomicU32::new(0),
            riser_on: std::array::from_fn(|_| AtomicBool::new(true)),
            phase_seq: std::array::from_fn(|k| AtomicU8::new(super::modes::phase::OPENING[k])),
            phase_zero: AtomicU64::new(f64::NAN.to_bits()),
            out: Out { pos: AtomicF32::new(0.0), rate: AtomicF32::new(0.0), peak: AtomicF32::new(0.0), fader: AtomicF32::new(1.0), reel_behind: AtomicF32::new(0.0), crank_step: AtomicU32::new(0), crank_plucks: AtomicU32::new(0), bow_amp: AtomicF32::new(0.0), step_now: AtomicU32::new(0), step_notes: AtomicU32::new(0), jug_pos: std::array::from_fn(|_| AtomicF32::new(0.0)), jug_sounding: AtomicU32::new(0), jug_pending: AtomicBool::new(false), jug_switches: AtomicU32::new(0), jug_zero: AtomicF32::new(0.0), flip_pos: AtomicF32::new(0.0), flip_zero: AtomicF32::new(0.0), flip_on: AtomicU32::new(0), flip_plays: AtomicU32::new(0), roll_hits: AtomicU32::new(0), roll_on: AtomicU32::new(0), roll_gain: AtomicF32::new(0.0), roll_semis: AtomicF32::new(0.0), riser_wind: AtomicF32::new(0.0), riser_drops: AtomicU32::new(0), riser_rate: AtomicU32::new(0), phase_step: std::array::from_fn(|_| AtomicU32::new(0)), phase_notes: std::array::from_fn(|_| AtomicU32::new(0)), phase_at: std::array::from_fn(|_| AtomicF32::new(0.0)) },
        }
    }
    pub fn get(&self, i: usize) -> i32 {
        self.t.get(i)
    }
    pub fn mode(&self) -> i32 {
        self.t.get(P_MODE).clamp(0, MODES as i32 - 1)
    }
    /// The screen thread puts a sound on the platter. It keeps its own `Arc` to every sound it has put here until
    /// the audio thread has moved on (`sound_ack`), so the audio thread never frees one.
    pub fn put_sound(&self, s: &Arc<Sound>) {
        if let Ok(mut g) = self.sound.lock() {
            *g = Some(Arc::clone(s));
            self.sound_gen.fetch_add(1, Relaxed);
        }
    }
    pub fn jump_to_cue(&self, k: usize) {
        let n = (self.cue_jump.load(Relaxed) >> 8).wrapping_add(1) & 0xFF_FFFF;
        self.cue_jump.store(n << 8 | (k as u32 & 3), Relaxed);
    }
    pub fn press(&self, k: usize, down: bool) {
        if down && !self.pads[k].load(Relaxed) {
            self.hits[k].fetch_add(1, Relaxed);
        }
        self.pads[k].store(down, Relaxed);
    }
    pub fn lift_all(&self) {
        for p in self.pads.iter() {
            p.store(false, Relaxed);
        }
        self.touched.store(false, Relaxed);
        for h in self.hands.iter() {
            h.set(0.0);
        }
    }
}
