//! A multi-track step sequencer, in the spirit of Sugar Bytes'
//! DrumComputer -- not a clone of it. DrumComputer is a full commercial
//! drum-synth workstation (8 three-layer synth engines, full mod matrix,
//! mixer/FX chain, 16 patterns with per-track tempo/direction, rolls,
//! probability, humanize, MIDI export...); matching that 1:1 is a
//! multi-week build. This is the rhythm-machine core of it, built for
//! what this sim actually has: 4 independent tracks, 16 steps each,
//! swing, and per-track choice of instrument --
//!   - Drum: a small built-in synth voice (Kick/Snare/Hat/Clap).
//!   - Plaits: a real Mutable Plaits voice (see plaits_ffi.rs) running
//!     any of its 24 engines -- the same DSP the Plaits app uses, just
//!     triggered from a pattern instead of held notes.
//!   - Sample: a one-shot WAV loaded from the `samples/` folder at the
//!     project root (decoded once at startup via the `hound` crate; new
//!     files need an app/sim restart to be picked up -- no live-reload).
//!
//! MPC-leaning additions on top of that DrumComputer core (this is
//! where the "groovebox" side of the sim leans more MPC than
//! DrumComputer, which has neither of these): **Pattern** banks (8
//! independently-savable step patterns per the same 8 tracks --
//! switching one in copies its saved step/pitch/rolls/delay data over
//! the live one, see `PatternSnapshot`/`switch_pattern`), a **Song**
//! mode that chains patterns in order with a per-slot repeat count and
//! loops the whole arrangement, and a **Pads** performance bank -- 16
//! one-shot WAV pads (same `SampleSlot`/`decode_wav` sample library
//! as a Sample-instrument track), playable live off the grid
//! independent of the step-sequenced tracks, each choking itself on
//! retrigger.
//!
//! Explicitly not included yet: per-pad velocity (this sim's `Input`
//! has no velocity, only held/not-held), multiple pad banks (A-D),
//! sample chopping/slicing, note repeat, a mod matrix, remix/
//! auto-fill, MIDI export. All natural follow-ups, being added slowly
//! one at a time.
//!
//! Control surface: knob1 browses the menu (Global BPM/Swing, or one of
//! the 8 Track groups -- each track's own leaf set depends on its
//! current Instrument, same idea as Plaits' per-engine parameter
//! labels). knob2 edits the selected leaf; both knobs reset on press.
//! The 4x4 grid always shows/edits the 16 steps of whichever track
//! you're currently browsing in the menu (or last were, while on
//! Global) -- not a fixed track, and not flattened into a strip, same
//! physical-layout mirroring Plaits' piano roll uses.
//!
//! The step clock lives in the audio processor, sample-accurate rather
//! than tied to the UI frame rate -- the same technique Plaits' LFOs
//! and the original single-track version of this app already used.

#[path = "sequencer_drums.rs"]
mod drums;

use crate::app::play_kit::{self as kit, KitConfig, Knob, Layer, PlayHost, PlayKit, Routes};
use crate::app::{App, Input};
use crate::apps::plaits::{ENGINE_NAMES, NUM_ENGINES};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::paramlist::ParamList;
use crate::plaits_ffi::{PlaitsParams, PlaitsVoice};
use crate::util::{accelerate, AtomicF32};
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const NUM_TRACKS: usize = 8;
const NUM_STEPS: usize = 16;
const MIN_BPM: f32 = 40.0;
const MAX_BPM: f32 = 300.0;
const DEFAULT_BPM: f32 = 120.0;
const MAX_SWING: f32 = 0.6; // higher starts to feel broken rather than "groovy"
/// How many independently-savable 8-track step patterns exist --
/// switching (`Selection::Pattern`) swaps every track's live step
/// data for a saved snapshot, MPC-style ("Sequence" in their
/// terminology), instead of this app only ever having the one pattern
/// it started with. See `PatternSnapshot`/`switch_pattern`.
const NUM_PATTERNS: usize = 8;
/// How many pattern slots a Song arrangement can chain together
/// before looping back to the first -- see `Selection::SongSlotPattern`
/// /`SongSlotRepeats`/`Params::song_length`.
const NUM_SONG_SLOTS: usize = 8;
/// The live-performance sample pads -- a single 16-pad bank (one-shot,
/// choke-per-pad) playable directly off the grid, independent of the
/// 8 step-sequenced tracks above. Real MPCs offer 4 banks (A-D, 64
/// pads); one bank is the honest scope for a first pass here -- see
/// the module doc comment.
const NUM_PADS: usize = 16;
const NUM_GROUPS: usize = 4 + NUM_TRACKS; // Global, Song, Pads, Kits, then one per track

/// (label, steps-per-beat). Index 3 ("1/16") is the default, matching
/// this app's original fixed behavior exactly, so existing patterns
/// don't change tempo/feel unless this is touched.
const SUBDIVISIONS: [(&str, f32); 7] = [("1/4", 1.0), ("1/8", 2.0), ("1/8T", 3.0), ("1/16", 4.0), ("1/16T", 6.0), ("1/32", 8.0), ("1/32T", 12.0)];
const DEFAULT_SUBDIVISION: usize = 3;
/// A per-track clock divider (`Selection::TrackRate`): stretches this
/// track's own steps to last N global pulses instead of one, on top
/// of the same shared `Params::subdivision`/BPM clock every track
/// already advances against -- the same idea `TrackParams::length`
/// already applies to the *count* of steps a track plays, just
/// applied to each step's *duration* instead. A synth-pad track set
/// to "4x" and a Length of 4 covers the same 16-pulse bar as a normal
/// 16-step drum track, but with 4 long-held notes instead of 16 short
/// ones -- program long pads with a handful of pads instead of typing
/// out the same sustained note across 16 fast steps. Index 0 ("1x")
/// is the default, matching every track's original fixed timing
/// exactly.
const TRACK_RATES: [(&str, usize); 6] = [("1x", 1), ("2x", 2), ("3x", 3), ("4x", 4), ("6x", 6), ("8x", 8)];
const DEFAULT_TRACK_RATE_INDEX: usize = 0;
/// Longest gap between a flam's grace note and the main hit, seconds. A flam
/// is two hits a few milliseconds apart -- far enough to hear as one fat
/// stroke, close enough not to sound like a separate note.
const MAX_FLAM_S: f32 = 0.040;
const MIN_FLAM_S: f32 = 0.012;
/// The grace note of a flam plays at this fraction of the main hit's level.
const FLAM_GRACE_GAIN: f32 = 0.45;
/// Lowest step velocity: 0 would be a silent step, which is what turning the
/// step off is for.
const MIN_STEP_VELOCITY: f32 = 0.05;
const DEFAULT_ACCENT: f32 = 0.5;
const MIN_ROLLS: u32 = 1;
const MAX_ROLLS: u32 = 4;
const DEFAULT_ROLLS: u32 = 1;
/// How far a step's own trigger can be nudged, as a fraction of the
/// step's own (post-swing) duration -- +/-40%, so a step can shift
/// noticeably without ever landing on top of its neighbor.
const MAX_STEP_DELAY_FRAC: f32 = 0.4;
/// Global timing/velocity randomization amount, 0..1 -- 1.0 nudges
/// timing by up to +/-15% of a step's duration and velocity by up to
/// +/-20%.
const MAX_HUMANIZE_TIME_FRAC: f32 = 0.15;
const MAX_HUMANIZE_VELOCITY_FRAC: f32 = 0.2;

/// A track's sound. "Other app" plays any instrument on the note bus
/// (see note_bus.rs), chosen by the track's Plays row.
const INSTRUMENT_NAMES: [&str; 4] = ["Drum", "Plaits", "Sample", "Other app"];
const INSTRUMENT_EXTERNAL: u32 = 3;
/// The four basic voices, then the TR-808/909 set (see `drums`).
const DRUM_KIND_NAMES: [&str; 4 + drums::KIND_NAMES.len()] = [
    "Kick", "Snare", "Hat", "Clap", "808 Kick", "909 Kick", "808 Snare", "909 Snare", "808 Clap", "909 Clap", "808 Hat C", "808 Hat O", "909 Hat C", "909 Hat O", "808 Tom", "909 Tom", "808 Rim",
    "808 Cowbell",
];
/// How many of them are the basic built-in voices.
const BASIC_DRUM_KINDS: usize = 4;
const SAMPLES_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/samples");

/// Shortens `s` to at most `max` characters (plus a "..." marker when
/// it actually had to cut something) -- needed for sample pack/type/
/// file names, which come straight from real names on disk and,
/// unlike most other strings this app displays, have no length this
/// codebase controls. Character-counted, not byte-counted, so it
/// can't panic slicing into the middle of a multi-byte UTF-8 character.
fn truncate_display(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(max).collect::<String>())
    }
}

fn bump(value: &AtomicF32, delta: i32, sensitivity: f32) {
    let next = (value.get() + accelerate(delta) * sensitivity * 0.05).clamp(0.0, 1.0);
    value.set(next);
}

/// A one-shot sample: mono, kept at its native rate once decoded.
/// Playback resamples live with the same linear-interpolation
/// technique PlaitsVoice's own resampler already uses, so no per-load
/// resampling pass is needed.
///
/// Decoding is lazy, not eager: scanning `samples/` to build the name
/// and the pack/type tree only touches the filesystem (`read_dir` +
/// filenames), which is fast even for hundreds of files -- it's
/// *decoding* hundreds of real WAVs up front that was slow enough to
/// add double-digit seconds to every single launch, whether or not a
/// track ever plays that pack. `decoded()` defers the actual decode
/// to the first time a slot is actually needed, and caches it after
/// that -- `OnceLock` makes that safe to call from any thread
/// (including the audio thread, on a track's first trigger) without
/// a decode ever running twice for the same slot.
struct SampleSlot {
    name: String,
    path: std::path::PathBuf,
    decoded: std::sync::OnceLock<(Vec<f32>, f32)>,
}

impl SampleSlot {
    fn new(path: std::path::PathBuf) -> Self {
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("?").to_string();
        Self { name, path, decoded: std::sync::OnceLock::new() }
    }

    /// (data, native rate), decoding on first call and reusing the
    /// cached result afterward. A file that fails to decode resolves
    /// to an empty, silent slot rather than panicking or retrying
    /// every call.
    fn decoded(&self) -> (&[f32], f32) {
        let (data, rate) = self.decoded.get_or_init(|| match decode_wav(&self.path) {
            Ok(result) => result,
            Err(e) => {
                eprintln!("sequencer: couldn't load {}: {e}", self.path.display());
                (Vec::new(), 44100.0)
            }
        });
        (data.as_slice(), *rate)
    }
}

/// One sample-pack folder directly under `samples/` (e.g. "808 Pack"),
/// holding one or more type subfolders (e.g. "Kick", "Snare") -- the
/// `samples/<pack>/<type>/<file>.wav` layout. A pack's `types` is
/// never empty (packs with none are dropped while scanning).
struct SamplePack {
    name: String,
    types: Vec<SampleType>,
}

/// One type subfolder within a pack. `sample_indices` are positions
/// into the flat `Params::samples` Vec, in the order files were found
/// -- keeps the audio side (which only ever needs "one flat list, one
/// index") completely unaware this tree exists.
struct SampleType {
    name: String,
    sample_indices: Vec<usize>,
}

fn is_wav(path: &Path) -> bool {
    path.is_file() && path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("wav"))
}

fn sorted_dir_entries(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out: Vec<_> = std::fs::read_dir(dir).map(|e| e.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    out.sort();
    out
}

/// Scans every .wav found under SAMPLES_DIR -- filenames and folder
/// structure only, no decoding (see `SampleSlot`). Builds both the
/// flat list the audio side plays from and the pack/type tree the UI
/// browses, in one pass so their indices stay consistent by
/// construction. Loose .wav files sitting directly in `samples/` or
/// directly in a pack folder (no type subfolder) are grouped under a
/// synthetic "(loose)" type, so the old flat layout still works
/// without requiring the new folder structure.
fn load_samples(root: &Path) -> (Vec<SampleSlot>, Vec<SamplePack>) {
    let mut slots = Vec::new();
    let mut packs = Vec::new();

    let mut load_wavs_into = |paths: Vec<std::path::PathBuf>| -> Vec<usize> {
        let mut indices = Vec::new();
        for path in paths {
            if !is_wav(&path) {
                continue;
            }
            indices.push(slots.len());
            slots.push(SampleSlot::new(path));
        }
        indices
    };

    let root_entries = sorted_dir_entries(root);

    // Loose .wav files directly under samples/ -- a synthetic pack so
    // the pre-existing flat layout keeps working.
    let root_loose = load_wavs_into(root_entries.iter().filter(|p| is_wav(p)).cloned().collect());
    if !root_loose.is_empty() {
        packs.push(SamplePack { name: "(root)".into(), types: vec![SampleType { name: "(loose)".into(), sample_indices: root_loose }] });
    }

    for pack_path in root_entries.iter().filter(|p| p.is_dir()) {
        let pack_name = pack_path.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
        let pack_entries = sorted_dir_entries(pack_path);
        let mut types = Vec::new();

        let loose = load_wavs_into(pack_entries.iter().filter(|p| is_wav(p)).cloned().collect());
        if !loose.is_empty() {
            types.push(SampleType { name: "(loose)".into(), sample_indices: loose });
        }

        for type_path in pack_entries.iter().filter(|p| p.is_dir()) {
            let type_name = type_path.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
            let indices = load_wavs_into(sorted_dir_entries(type_path));
            if !indices.is_empty() {
                types.push(SampleType { name: type_name, sample_indices: indices });
            }
        }

        if !types.is_empty() {
            packs.push(SamplePack { name: pack_name, types });
        }
    }

    (slots, packs)
}

/// The flat sample index a track's chosen (pack, type, file-position)
/// resolves to, or None if any of the three is out of range (e.g. no
/// packs found at all).
fn resolve_sample(packs: &[SamplePack], pack: usize, ty: usize, file: usize) -> Option<usize> {
    packs.get(pack)?.types.get(ty)?.sample_indices.get(file).copied()
}

/// How many on-disk kit slots exist -- same size as `NUM_PATTERNS`,
/// no particular reason they need to match beyond both being a
/// reasonable, knob-browsable count.
const NUM_KITS: usize = 8;
const KITS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/kits");

/// A saved pad bank -- every pad's sample (by *name*, not flat index:
/// indices shift if the sample library changes between saving and
/// loading a kit, but a real file's name is stable) plus its chop
/// points and volume. Serialized as plain TOML via `serde` (already a
/// dependency for `manifest.rs`'s own app manifests), one file per
/// slot under `kits/`.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Kit {
    pads: Vec<KitPad>,
}

#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
struct KitPad {
    /// `None` for an empty pad -- matches `Params::pad_sample`'s own
    /// `NO_SOURCE` meaning, just spelled as an absent value instead of
    /// a sentinel int since this is a human-readable file, not a
    /// packed atomic.
    sample: Option<String>,
    start: f32,
    end: f32,
    volume: f32,
}

fn kit_path(dir: &Path, slot: usize) -> std::path::PathBuf {
    dir.join(format!("kit_{}.toml", slot + 1))
}

fn decode_wav(path: &Path) -> Result<(Vec<f32>, f32), Box<dyn std::error::Error>> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let max = (1i64 << spec.bits_per_sample.saturating_sub(1).max(1)).max(1) as f32;
            reader.samples::<i32>().collect::<Result<Vec<i32>, _>>()?.into_iter().map(|s| s as f32 / max).collect()
        }
    };
    let mono = if channels > 1 {
        raw.chunks(channels).map(|c| c.iter().sum::<f32>() / channels as f32).collect()
    } else {
        raw
    };
    Ok((mono, spec.sample_rate as f32))
}

/// Every editable row, always scoped to a track index except the two
/// Global ones.
#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Running,
    Bpm,
    Swing,
    Subdivision,
    Humanize,
    Instrument(usize),
    /// Toggles Grid Edit mode for this track (see `SequencerApp::tick`'s
    /// `grid_edit_track` branch) -- while on, the grid stops toggling
    /// steps on/off and both knobs are repurposed for browsing every
    /// step and setting its note instead.
    GridEdit(usize),
    DrumKind(usize),
    PlaitsEngine(usize),
    PlaitsHarmonics(usize),
    PlaitsTimbre(usize),
    SamplePack(usize),
    SampleType(usize),
    SampleFile(usize),
    Pitch(usize),
    /// Pitch offset (semitones, added on top of the track's own
    /// `Pitch`) for whichever step was most recently touched on the
    /// grid -- see `SequencerApp::last_touched_step`. One shared leaf
    /// rather than 16 per track, so touching a pad and turning knob2
    /// is how you tune that pad, without a 16-entry submenu.
    StepPitch(usize),
    /// How many times the focused step retriggers within its own
    /// duration -- same "last touched pad" convention as StepPitch.
    StepRolls(usize),
    /// How far into its own duration the focused step's hit(s) are
    /// pushed -- same "last touched pad" convention as StepPitch.
    StepDelay(usize),
    /// How hard the focused step hits, 5..100% -- same "last touched pad"
    /// convention as StepPitch.
    StepVelocity(usize),
    /// Marks the focused step as accented: it plays louder by the track's
    /// `Accent` amount (the TR-style accent a groove leans on).
    StepAccent(usize),
    /// A grace note just before the focused step's main hit.
    StepFlam(usize),
    /// Chance (0..100%) the focused step plays, on top of the track's own
    /// Probability.
    StepProb(usize),
    /// How much louder an accented step is, per track.
    Accent(usize),
    Decay(usize),
    /// An "Other app" track's instrument.
    Plays(usize),
    /// Setting `.1` of the instrument track `.0` plays, listed under Plays.
    InstSetting(usize, usize),
    Volume(usize),
    Probability(usize),
    Mute(usize),
    /// If any track is soloed, only soloed tracks are audible -- see
    /// `SequencerProcessor::process`'s render loop.
    Solo(usize),
    /// How many of this track's 16 steps play before wrapping back to
    /// 0 -- see `TrackParams::length`'s doc comment for the polymeter
    /// effect a length shorter than another track's creates.
    Length(usize),
    /// How many global pulses each of this track's steps lasts -- see
    /// `TrackParams::rate_div`'s doc comment.
    TrackRate(usize),
    /// Refills this track's whole 16-step pattern with a fresh random
    /// on/off pattern -- press-only action, same "hold SELECT" idiom
    /// as Anemone/Madness's Randomize.
    RandomizePattern(usize),
    /// Turns every one of this track's 16 steps off -- press-only
    /// action, same idiom as `RandomizePattern`.
    ClearPattern(usize),

    // --- Pattern banks ---
    /// Which of the `NUM_PATTERNS` saved patterns is currently live --
    /// see `switch_pattern`.
    Pattern,

    // --- Song mode ---
    SongMode,
    /// How many of the `NUM_SONG_SLOTS` song slots are part of the
    /// arrangement before it loops.
    SongLength,
    /// Which pattern song slot `s` plays -- "last touched" convention
    /// doesn't apply here (there's no grid to touch a song slot with),
    /// so these are real per-slot leaves, same as a track's own
    /// per-track leaves.
    SongSlotPattern(usize),
    SongSlotRepeats(usize),

    // --- Pad performance bank ---
    /// Toggles Pad Perform mode -- while on, the grid stops editing
    /// whatever track/step it normally would and instead triggers the
    /// 16 pads directly (see `SequencerApp::tick_pad_perform`), same
    /// "takes over the grid" convention as `GridEdit`.
    PadPerform,
    /// The focused pad's sample -- one flat browse across every
    /// sample this build found (see `Params::samples`), not a
    /// pack/type/file drill-down like a track's own Sample instrument
    /// uses. Acts on `SequencerApp::last_touched_pad`, same "last
    /// touched" convention `StepPitch` etc. use for steps. While Pad
    /// Perform is on, knob2 also cycles this directly whenever the
    /// menu is sitting on a Group row (not drilled into a specific
    /// leaf) -- see `tick_pad_perform` -- so setting up a pad never
    /// strictly requires opening this menu at all.
    PadFile,
    /// Chop points into the focused pad's resolved sample, 0..1 --
    /// see `Params::pad_start`/`pad_end`.
    PadStart,
    PadEnd,
    PadVolume,
    /// Re-chops the *whole* pad bank: takes whichever sample is on the
    /// focused pad and assigns that same sample to all 16 pads, each
    /// with a different 1/16th Start/End slice -- press-only action,
    /// same idiom as `RandomizePattern`.
    AutoChopToPads,
    /// Spreads 16 consecutive samples (starting from whichever one is
    /// on the focused pad) across all 16 pads in order, each at its
    /// full length (Start 0%/End 100%) -- the fast way to load a
    /// whole folder of one-shots without dialing in each pad one at a
    /// time: browse to the first sample you want, press this, done.
    /// Press-only action, same idiom as `AutoChopToPads`.
    FillBankFromHere,

    // --- Kits: saved/recalled pad-bank presets (see `Kit`) ---
    /// Which of the `NUM_KITS` on-disk kit slots `SaveKit`/`LoadKit`
    /// act on.
    KitSlot,
    /// Writes the pad bank's current samples/chop points/volumes to
    /// the browsed kit slot -- press-only action.
    SaveKit,
    /// Loads the browsed kit slot's saved pad bank over the live one
    /// -- press-only action. A slot that's never been saved, or whose
    /// file no longer parses, does nothing (see `Kit::load`).
    LoadKit,
}

impl Selection {
    /// The track this leaf belongs to, or None for the Global leaves.
    fn track(&self) -> Option<usize> {
        match *self {
            Selection::Running | Selection::Bpm | Selection::Swing | Selection::Subdivision | Selection::Humanize => None,
            Selection::Instrument(t)
            | Selection::GridEdit(t)
            | Selection::DrumKind(t)
            | Selection::PlaitsEngine(t)
            | Selection::PlaitsHarmonics(t)
            | Selection::PlaitsTimbre(t)
            | Selection::SamplePack(t)
            | Selection::SampleType(t)
            | Selection::SampleFile(t)
            | Selection::Pitch(t)
            | Selection::StepPitch(t)
            | Selection::StepRolls(t)
            | Selection::StepDelay(t)
            | Selection::StepVelocity(t)
            | Selection::StepAccent(t)
            | Selection::StepFlam(t)
            | Selection::StepProb(t)
            | Selection::Accent(t)
            | Selection::Decay(t)
            | Selection::Plays(t)
            | Selection::InstSetting(t, _)
            | Selection::Volume(t)
            | Selection::Probability(t)
            | Selection::Mute(t)
            | Selection::Solo(t)
            | Selection::Length(t)
            | Selection::TrackRate(t)
            | Selection::RandomizePattern(t)
            | Selection::ClearPattern(t) => Some(t),
            Selection::Pattern
            | Selection::SongMode
            | Selection::SongLength
            | Selection::SongSlotPattern(_)
            | Selection::SongSlotRepeats(_)
            | Selection::PadPerform
            | Selection::PadFile
            | Selection::PadStart
            | Selection::PadEnd
            | Selection::PadVolume
            | Selection::AutoChopToPads
            | Selection::FillBankFromHere
            | Selection::KitSlot
            | Selection::SaveKit
            | Selection::LoadKit => None,
        }
    }
}

#[derive(Clone, Copy)]
enum Row {
    Group(usize),
    Leaf(Selection),
}

struct TrackParams {
    steps: [AtomicBool; NUM_STEPS],
    instrument: AtomicU32,
    drum_kind: AtomicU32,
    plaits_engine: AtomicU32,
    plaits_harmonics: AtomicF32,
    plaits_timbre: AtomicF32,
    /// Which pack/type/file this track's Sample instrument is set to
    /// -- `sample_file` is a position within that (pack, type)'s
    /// list, not a flat index (see `resolve_sample`).
    sample_pack: AtomicUsize,
    sample_type: AtomicUsize,
    sample_file: AtomicUsize,
    pitch: AtomicI32,
    /// Per-step pitch offset (semitones), added on top of `pitch` --
    /// defaults to 0, so an untouched pattern plays at the track's
    /// base pitch exactly as before this existed.
    step_pitch: [AtomicI32; NUM_STEPS],
    /// How many evenly-spaced times this step retriggers within its
    /// own (post-swing) duration -- 1 (default) means just the one
    /// normal hit, matching every pattern that hasn't touched this.
    step_rolls: [AtomicU32; NUM_STEPS],
    /// How far into its own (post-swing) duration this step's hit(s)
    /// are pushed, as a fraction 0..MAX_STEP_DELAY_FRAC -- 0.0
    /// (default) means right on the beat, exactly as before this
    /// existed. Forward-only: nudging a step *earlier* would need
    /// look-ahead scheduling this sim doesn't have.
    step_delay: [AtomicF32; NUM_STEPS],
    /// Per-step hit strength, `MIN_STEP_VELOCITY..=1` (default 1: every pattern
    /// that hasn't touched it plays exactly as before).
    step_vel: [AtomicF32; NUM_STEPS],
    step_accent: [AtomicBool; NUM_STEPS],
    /// 0..1 of `MIN_FLAM_S..MAX_FLAM_S`; 0 is no flam.
    step_flam: [AtomicF32; NUM_STEPS],
    /// Per-step chance the step plays, 0..1 (default 1).
    step_prob: [AtomicF32; NUM_STEPS],
    /// How much louder an accented step plays: gain is 1 + this.
    accent: AtomicF32,
    decay: AtomicF32,
    volume: AtomicF32,
    /// Track-wide chance (0..1) that an active step actually sounds --
    /// rolled fresh per step, independent of every other track.
    probability: AtomicF32,
    mute: AtomicBool,
    /// If any track is soloed, only soloed tracks reach the output
    /// (mute is ignored while that's true) -- same convention as most
    /// DAWs/grooveboxes. See `SequencerProcessor::process`'s render loop.
    solo: AtomicBool,
    /// How many of this track's 16 steps actually play before
    /// wrapping back to step 0 -- 16 (default) is the whole pattern,
    /// same as every pattern that hasn't touched this. A shorter
    /// length here than another track's creates a polymeter: the two
    /// tracks' loops drift in and out of phase with each other
    /// instead of always realigning every bar, since they wrap at
    /// different points against the *same* shared clock (see
    /// `Params::pulse`). Steps past `length` stay editable (toggling,
    /// Step Pitch, etc. all still work on them) -- only *playback*
    /// skips them, so shortening and later lengthening a track
    /// doesn't lose anything you'd already programmed.
    length: AtomicUsize,
    /// How many global pulses each of this track's steps lasts -- see
    /// `TRACK_RATES`/`Selection::TrackRate`. `1` (default) means this
    /// track advances a step every pulse, exactly as before this
    /// existed.
    rate_div: AtomicUsize,
    /// External modulation input (see modbus.rs) -- added on top of
    /// `volume` every block, live regardless of whether this app's own
    /// screen is the one showing, since every app's processor always
    /// runs now.
    ext_volume: Arc<AtomicF32>,
}

impl TrackParams {
    fn new(default_kind: u32, track_num: usize, modbus: &ModBus) -> Self {
        Self {
            steps: std::array::from_fn(|_| AtomicBool::new(false)),
            instrument: AtomicU32::new(0),
            drum_kind: AtomicU32::new(default_kind),
            plaits_engine: AtomicU32::new(0),
            plaits_harmonics: AtomicF32::new(0.5),
            plaits_timbre: AtomicF32::new(0.5),
            sample_pack: AtomicUsize::new(0),
            sample_type: AtomicUsize::new(0),
            sample_file: AtomicUsize::new(0),
            pitch: AtomicI32::new(0),
            step_pitch: std::array::from_fn(|_| AtomicI32::new(0)),
            step_rolls: std::array::from_fn(|_| AtomicU32::new(DEFAULT_ROLLS)),
            step_delay: std::array::from_fn(|_| AtomicF32::new(0.0)),
            step_vel: std::array::from_fn(|_| AtomicF32::new(1.0)),
            step_accent: std::array::from_fn(|_| AtomicBool::new(false)),
            step_flam: std::array::from_fn(|_| AtomicF32::new(0.0)),
            step_prob: std::array::from_fn(|_| AtomicF32::new(1.0)),
            accent: AtomicF32::new(DEFAULT_ACCENT),
            decay: AtomicF32::new(0.5),
            volume: AtomicF32::new(0.8),
            probability: AtomicF32::new(1.0),
            mute: AtomicBool::new(false),
            solo: AtomicBool::new(false),
            length: AtomicUsize::new(NUM_STEPS),
            rate_div: AtomicUsize::new(TRACK_RATES[DEFAULT_TRACK_RATE_INDEX].1),
            ext_volume: modbus.register(format!("Sequencer: Track {track_num} Volume")),
        }
    }
}

/// One saved copy of every track's step-level programming (on/off +
/// the three per-step modifiers) -- a plain, non-atomic snapshot, not
/// the live playing state itself. `Params::pattern_bank` holds
/// `NUM_PATTERNS` of these; switching the active pattern
/// (`switch_pattern`) copies the outgoing pattern's *live* atomics
/// into its slot here, then copies the incoming slot's saved values
/// back into those same live atomics -- so every other part of this
/// app (the processor's step-check loop, `tick()`'s grid toggling,
/// `draw()`'s grid sketch) keeps reading `TrackParams` exactly as it
/// always has, completely unaware patterns exist. Deliberately a
/// snapshot-swap rather than widening `TrackParams`'s own arrays with
/// a pattern dimension -- the latter would touch (and re-index) every
/// site in this file that already reads `tracks[t].steps[i]` directly,
/// this doesn't touch any of them.
#[derive(Clone, Copy)]
struct PatternSnapshot {
    steps: [bool; NUM_STEPS],
    step_pitch: [i32; NUM_STEPS],
    step_rolls: [u32; NUM_STEPS],
    step_delay: [f32; NUM_STEPS],
    step_vel: [f32; NUM_STEPS],
    step_accent: [bool; NUM_STEPS],
    step_flam: [f32; NUM_STEPS],
    step_prob: [f32; NUM_STEPS],
}

impl Default for PatternSnapshot {
    fn default() -> Self {
        Self { steps: [false; NUM_STEPS], step_pitch: [0; NUM_STEPS], step_rolls: [DEFAULT_ROLLS; NUM_STEPS], step_delay: [0.0; NUM_STEPS], step_vel: [1.0; NUM_STEPS], step_accent: [false; NUM_STEPS], step_flam: [0.0; NUM_STEPS], step_prob: [1.0; NUM_STEPS] }
    }
}

impl PatternSnapshot {
    fn capture(track: &TrackParams) -> Self {
        Self {
            steps: std::array::from_fn(|i| track.steps[i].load(Ordering::Relaxed)),
            step_pitch: std::array::from_fn(|i| track.step_pitch[i].load(Ordering::Relaxed)),
            step_rolls: std::array::from_fn(|i| track.step_rolls[i].load(Ordering::Relaxed)),
            step_delay: std::array::from_fn(|i| track.step_delay[i].get()),
            step_vel: std::array::from_fn(|i| track.step_vel[i].get()),
            step_accent: std::array::from_fn(|i| track.step_accent[i].load(Ordering::Relaxed)),
            step_flam: std::array::from_fn(|i| track.step_flam[i].get()),
            step_prob: std::array::from_fn(|i| track.step_prob[i].get()),
        }
    }

    fn apply(&self, track: &TrackParams) {
        for i in 0..NUM_STEPS {
            track.steps[i].store(self.steps[i], Ordering::Relaxed);
            track.step_pitch[i].store(self.step_pitch[i], Ordering::Relaxed);
            track.step_rolls[i].store(self.step_rolls[i], Ordering::Relaxed);
            track.step_delay[i].set(self.step_delay[i]);
            track.step_vel[i].set(self.step_vel[i]);
            track.step_accent[i].store(self.step_accent[i], Ordering::Relaxed);
            track.step_flam[i].set(self.step_flam[i]);
            track.step_prob[i].set(self.step_prob[i]);
        }
    }
}

/// Swaps the live step data for a different saved pattern -- a no-op
/// if `new_pattern` is already current. Fixed-size arrays/`Mutex`
/// only (no allocation), so this is safe to call from the audio
/// thread too (Song mode's automatic pattern changes, see
/// `SequencerProcessor::process`), not just from the UI thread
/// (`Selection::Pattern`).
fn switch_pattern(params: &Params, new_pattern: usize) {
    let new_pattern = new_pattern.min(NUM_PATTERNS - 1);
    let old_pattern = params.current_pattern.load(Ordering::Relaxed);
    if old_pattern == new_pattern {
        return;
    }
    let mut bank = params.pattern_bank.lock().unwrap();
    for t in 0..NUM_TRACKS {
        bank[old_pattern][t] = PatternSnapshot::capture(&params.tracks[t]);
    }
    for t in 0..NUM_TRACKS {
        bank[new_pattern][t].apply(&params.tracks[t]);
    }
    params.current_pattern.store(new_pattern, Ordering::Relaxed);
}

struct Params {
    bpm: AtomicF32,
    swing: AtomicF32,
    subdivision: AtomicUsize,
    /// Global 0..1 amount of subtle per-hit timing/velocity
    /// randomization -- 0.0 (default) changes nothing.
    humanize: AtomicF32,
    /// The transport: false (default -- see the module doc comment's
    /// "every app starts stopped" rule) until explicitly started.
    /// Stopping again pauses the step clock exactly where it is (no
    /// new steps fire) rather than resetting it, and still lets
    /// whatever's already decaying ring out -- see
    /// `SequencerProcessor::process`.
    running: AtomicBool,
    /// The shared clock's raw, monotonically-increasing tick count --
    /// *not* wrapped at 16 anymore (that's what let a single value
    /// mean "the current step" back when every track shared one
    /// length). Each track now derives its own playing step as
    /// `pulse % that track's length` (see `TrackParams::length`), so
    /// two tracks with different lengths drift against this same
    /// shared `pulse` instead of both wrapping in lockstep.
    pulse: AtomicUsize,
    tracks: [TrackParams; NUM_TRACKS],
    /// A one-shot "preview this step's sound now" pulse per track --
    /// set from the UI thread by Grid Edit mode's pad presses (see
    /// `SequencerApp::tick`) and consumed once by the audio thread
    /// (see `SequencerProcessor::process`), independent of the
    /// transport and this step's own on/off/probability/mute gating.
    /// Auditioning a note shouldn't require turning the step -- or
    /// the whole sequencer -- on first.
    audition_pending: [AtomicBool; NUM_TRACKS],
    audition_step: [AtomicUsize; NUM_TRACKS],
    /// Loaded once at construction and never mutated after -- safe to
    /// share with the audio thread as a plain `Vec` (no `Mutex`) since
    /// there's no live-reload.
    samples: Vec<SampleSlot>,
    /// The pack/type tree browsed via `Selection::SamplePack/Type/File`
    /// -- indices into `samples` (see `resolve_sample`), built once
    /// alongside it, same lifetime and sharing rules.
    sample_packs: Vec<SamplePack>,
    /// This app's rendered mono output, republished every block for
    /// another app (Clouds) to tap -- see audio_bus.rs.
    bus_out: Arc<Mutex<Vec<f32>>>,
    /// This app's channel fader in the Mixer app, plus its own
    /// modulation input -- see mixer_bus.rs.
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,

    // --- Pattern banks (see `PatternSnapshot`/`switch_pattern`) ---
    /// Every pattern's saved step data, `[pattern][track]`. The
    /// *currently playing* pattern's data instead lives directly in
    /// `tracks` -- this only holds the other, currently-inactive
    /// patterns' saved copies (plus, transiently, the active one's,
    /// the instant before a switch overwrites it -- see
    /// `switch_pattern`).
    pattern_bank: Mutex<[[PatternSnapshot; NUM_TRACKS]; NUM_PATTERNS]>,
    current_pattern: AtomicUsize,

    // --- Song mode (see `SequencerProcessor::process`'s song-advance
    // logic) ---
    song_mode: AtomicBool,
    /// Which pattern each song slot plays.
    song_slot_pattern: [AtomicUsize; NUM_SONG_SLOTS],
    /// How many times each slot's pattern repeats (a full 16-step bar
    /// each, regardless of that pattern's own per-track polymeter
    /// lengths -- see the processor's own doc comment) before Song
    /// mode advances to the next slot.
    song_slot_repeats: [AtomicUsize; NUM_SONG_SLOTS],
    /// How many of the `NUM_SONG_SLOTS` are actually part of the
    /// arrangement before it loops back to slot 0.
    song_length: AtomicUsize,
    /// Which slot is currently playing -- written by the audio thread
    /// (`SequencerProcessor`), read by the UI for the Song strip's
    /// live highlight. Meaningless (and unread) while `song_mode` is
    /// off.
    song_pos: AtomicUsize,

    // --- Pad performance bank (see `SequencerApp::tick_pad_perform`) ---
    /// Flat index into `samples` -- `crate::audio_bus::NO_SOURCE`
    /// (the default) means "empty". One flat browse rather than a
    /// pack/type/file drill-down (unlike a track's own Sample
    /// instrument): setting up a pad is meant to be fast, and 16 pads
    /// each needing 3 menu levels was exactly the "menu-divey" setup
    /// flow this build moved away from -- see also
    /// `Selection::FillBankFromHere` and `tick_pad_perform`'s
    /// always-live knob2 shortcut.
    pad_sample: [AtomicUsize; NUM_PADS],
    /// Trim points into the resolved sample, 0..1 of its total length
    /// -- how a sample gets "chopped" across pads: assign the same
    /// sample to several pads with different Start/End, or use
    /// `Selection::AutoChopToPads` to do that automatically in 16
    /// equal slices. `end <= start` plays nothing (see
    /// `SamplePlayer::trigger_chop`).
    pad_start: [AtomicF32; NUM_PADS],
    pad_end: [AtomicF32; NUM_PADS],
    pad_volume: [AtomicF32; NUM_PADS],
    /// One-shot "trigger this pad now" pulse, same convention as
    /// `audition_pending` -- set by a grid press while
    /// `Selection::PadPerform` is on, consumed once by the audio
    /// thread.
    pad_pending: [AtomicBool; NUM_PADS],

    // --- Kits: saved/recalled pad-bank presets (see `Kit`) ---
    kit_slot: AtomicUsize,
}

impl Params {
    fn new(modbus: &ModBus, audio_bus: &AudioBus, mixer_bus: &MixerBus) -> Self {
        let (samples, sample_packs) = load_samples(Path::new(SAMPLES_DIR));
        let (mix_level, ext_mix_level) = mixer_bus.register("Sequencer", modbus);
        Self {
            bpm: AtomicF32::new(DEFAULT_BPM),
            swing: AtomicF32::new(0.0),
            subdivision: AtomicUsize::new(DEFAULT_SUBDIVISION),
            humanize: AtomicF32::new(0.0),
            running: AtomicBool::new(false),
            pulse: AtomicUsize::new(0),
            tracks: std::array::from_fn(|i| TrackParams::new((i % BASIC_DRUM_KINDS) as u32, i + 1, modbus)),
            audition_pending: std::array::from_fn(|_| AtomicBool::new(false)),
            audition_step: std::array::from_fn(|_| AtomicUsize::new(0)),
            samples,
            sample_packs,
            bus_out: audio_bus.register("Sequencer"),
            mix_level,
            ext_mix_level,
            pattern_bank: Mutex::new(std::array::from_fn(|_| std::array::from_fn(|_| PatternSnapshot::default()))),
            current_pattern: AtomicUsize::new(0),
            song_mode: AtomicBool::new(false),
            // Slot `s` defaults to pattern `s` -- an untouched song
            // still does *something* sensible (plays patterns 0..7 in
            // order once each) rather than looping silence.
            song_slot_pattern: std::array::from_fn(|s| AtomicUsize::new(s % NUM_PATTERNS)),
            song_slot_repeats: std::array::from_fn(|_| AtomicUsize::new(1)),
            song_length: AtomicUsize::new(NUM_SONG_SLOTS),
            song_pos: AtomicUsize::new(0),
            pad_sample: std::array::from_fn(|_| AtomicUsize::new(crate::audio_bus::NO_SOURCE)),
            pad_start: std::array::from_fn(|_| AtomicF32::new(0.0)),
            pad_end: std::array::from_fn(|_| AtomicF32::new(1.0)),
            pad_volume: std::array::from_fn(|_| AtomicF32::new(0.8)),
            pad_pending: std::array::from_fn(|_| AtomicBool::new(false)),
            kit_slot: AtomicUsize::new(0),
        }
    }
}

pub struct SequencerApp {
    params: Arc<Params>,
    sensitivity: Arc<AtomicF32>,
    nav_speed: Arc<AtomicF32>,
    list: ParamList,
    expanded: [bool; NUM_GROUPS],
    /// Which track the grid edits while browsing Global (whose leaves
    /// aren't track-scoped) -- keeps the grid from going blank.
    last_track: usize,
    /// The step index a grid press most recently touched, per track --
    /// what `Selection::StepPitch` edits (see its doc comment).
    last_touched_step: [usize; NUM_TRACKS],
    prev_grid: [bool; 16],
    /// `Some(track)` while Grid Edit mode is active for that track --
    /// see `Selection::GridEdit` and `tick()`'s early-return branch.
    /// `None` (the default) is the normal menu/grid-toggle behavior.
    grid_edit_track: Option<usize>,
    /// Tick accumulator for scrolling the focused step with knob1
    /// while Grid Edit is active -- same accumulate-until-nav_speed
    /// algorithm `ParamList::navigate` uses, just applied to
    /// `last_touched_step` instead of a menu row.
    grid_edit_accum: i32,
    /// UI-thread-only RNG for `Selection::RandomizePattern` -- doesn't
    /// need to be shared with the audio thread, unlike the per-track
    /// RNGs `TrackVoice` uses for Humanize/probability.
    rng: u32,
    /// `true` while Pad Perform mode is active -- see
    /// `Selection::PadPerform` and `tick_pad_perform`.
    pad_perform: bool,
    /// The pad a grid press most recently focused -- what
    /// `Selection::PadFile/Start/End/Volume` all edit.
    last_touched_pad: usize,
    /// The shared play view (play_kit.rs). Its two native layers are
    /// this app's own Step and Pad Perform grid modes, kept in step with
    /// `pad_perform` (see `sync_pad_layer`).
    kit: PlayKit,
    /// Per track: where an "Other app" track's notes go; the sending ends
    /// go to the audio thread with the processor.
    track_routes: Vec<NoteRoute>,
    track_outs: Vec<NoteOut>,
}

/// The Sequencer's own pad layers: the step grid, and the Pad Perform
/// bank. Labels match what F2 always showed for these two modes.
const LAYER_STEP: u8 = 0;
const LAYER_PAD: u8 = 1;
const STEP_LAYER: &str = "STEP";
const PAD_LAYER: &str = "PAD";

/// The play view's controls, most important first. Per-track ones act
/// on the selected track (`last_track`, which D-pad up/down picks on the
/// play view); step-level ones on that track's last touched step.
/// Tempo/swing and the selected track's level/decay are what you ride
/// while a pattern plays, so they get the first knob pairs.
const C_TEMPO: usize = 0;
const C_SWING: usize = 1;
const C_LEVEL: usize = 2;
const C_DECAY: usize = 3;
const C_PROBABILITY: usize = 4;
const C_HUMANIZE: usize = 5;
const C_HARMONICS: usize = 6;
const C_TIMBRE: usize = 7;
const C_TRACK: usize = 8;
const C_PATTERN: usize = 9;
const C_STEP_PITCH: usize = 10;
const C_STEP_ROLLS: usize = 11;
const C_PITCH: usize = 12;
const C_LENGTH: usize = 13;
const C_MUTE: usize = 14;
const C_SOLO: usize = 15;
const NUM_CONTROLS: usize = 16;
/// The menu's Pitch/Step Pitch rows are unbounded; this only bounds where
/// the dial (and a moment) can put them. Two octaves each way covers any
/// drum retune or melodic step a 16-pad pattern realistically uses.
const PITCH_SPAN: i32 = 24;

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "sequencer",
        layers: vec![Layer::Native(LAYER_STEP, STEP_LAYER), Layer::Native(LAYER_PAD, PAD_LAYER), Layer::Controls, Layer::Moments],
        hero: vec![[C_TEMPO, C_SWING], [C_LEVEL, C_DECAY], [C_PROBABILITY, C_HUMANIZE], [C_HARMONICS, C_TIMBRE]],
        // D-pad up/down picks the track the pads and per-track knobs
        // act on -- the move a drum-machine player makes constantly,
        // and without it the play view would be stuck on one track.
        browse: Some(C_TRACK),
        // Stick: decay (tight to boomy) on X, swing on Y -- both reshape
        // the groove live without touching the programmed steps. Hands:
        // humanize (loosen the timing), and tempo (rush the groove;
        // springs back to the set BPM on letting go). All four work
        // whatever instrument the track uses, unlike Plaits' timbre.
        routes: Routes { stick_x: Some(C_DECAY), stick_y: Some(C_SWING), hand_l: Some(C_HUMANIZE), hand_r: Some(C_TEMPO) },
        throws: Vec::new(),
        midi_to_pads: true,
        own_expression: false,
    }
}

// --- Sequencer's own palette: punchy hot red on near-black, not a
// device-wide theme -- classic drum-machine energy (the red accent
// lighting of a TR-style rhythm machine), matching this app's own
// groovebox/DrumComputer character. ---

const SEQUENCER_BG: Rgb565 = Rgb565::new(1, 1, 1);
const SEQUENCER_TITLE: Rgb565 = Rgb565::new(31, 56, 27);
const SEQUENCER_ACCENT: Rgb565 = Rgb565::new(31, 14, 7);
const SEQUENCER_DIM: Rgb565 = Rgb565::new(15, 20, 10);
const SEQUENCER_STEP_TRIMMED: Rgb565 = Rgb565::new(1, 2, 1);
const SEQUENCER_STEP_ACTIVE: Rgb565 = Rgb565::new(12, 6, 3);
const SEQUENCER_STEP_OFF: Rgb565 = Rgb565::new(3, 3, 3);
const SEQUENCER_BORDER_DIM: Rgb565 = Rgb565::new(10, 8, 8);
const SEQUENCER_LABEL_TRIMMED: Rgb565 = Rgb565::new(5, 4, 4);

impl SequencerApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> Self {
        Self {
            params: Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus)),
            sensitivity,
            nav_speed,
            list: ParamList::new(),
            expanded: [true; NUM_GROUPS],
            last_track: 0,
            last_touched_step: [0; NUM_TRACKS],
            prev_grid: [false; 16],
            grid_edit_track: None,
            grid_edit_accum: 0,
            rng: 0x9E3779B9,
            pad_perform: false,
            last_touched_pad: 0,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            track_routes: Vec::new(),
            track_outs: Vec::new(),
        }
        .with_notes(None)
    }

    /// Lets "Other app" tracks play other apps (see note_bus.rs).
    pub fn with_notes(mut self, bus: Option<Arc<NoteBus>>) -> Self {
        let (routes, outs): (Vec<_>, Vec<_>) = (0..NUM_TRACKS).map(|t| NoteRoute::new(bus.clone(), &format!("Sequencer T{}", t + 1), "sequencer", false)).unzip();
        self.track_routes = routes;
        self.track_outs = outs;
        self
    }

    fn next_rand01(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f32 / u32::MAX as f32
    }

    /// Refills a track's whole pattern with a fresh random on/off
    /// choice per step -- ~40% density, a reasonable "sounds like a
    /// pattern, not noise" starting point rather than a coin-flip 50%.
    fn randomize_pattern(&mut self, track: usize) {
        const DENSITY: f32 = 0.4;
        for i in 0..NUM_STEPS {
            let on = self.next_rand01() < DENSITY;
            self.params.tracks[track].steps[i].store(on, Ordering::Relaxed);
        }
    }

    fn group_name(&self, g: usize) -> String {
        match g {
            0 => "Global".into(),
            1 => "Song".into(),
            2 => "Pads".into(),
            3 => "Kits".into(),
            _ => format!("Track {}", g - 3),
        }
    }

    /// Track groups' leaves depend on that track's current Instrument --
    /// same idea as Plaits relabeling Harmonics/Timbre/Morph per engine,
    /// just changing leaf *count* here instead of just labels.
    fn group_leaves(&self, g: usize) -> Vec<Selection> {
        if g == 0 {
            return vec![Selection::Running, Selection::Bpm, Selection::Swing, Selection::Subdivision, Selection::Humanize, Selection::Pattern];
        }
        if g == 1 {
            let mut leaves = vec![Selection::SongMode, Selection::SongLength];
            for s in 0..NUM_SONG_SLOTS {
                leaves.push(Selection::SongSlotPattern(s));
                leaves.push(Selection::SongSlotRepeats(s));
            }
            return leaves;
        }
        if g == 2 {
            return vec![
                Selection::PadPerform,
                Selection::PadFile,
                Selection::PadStart,
                Selection::PadEnd,
                Selection::PadVolume,
                Selection::AutoChopToPads,
                Selection::FillBankFromHere,
            ];
        }
        if g == 3 {
            return vec![Selection::KitSlot, Selection::SaveKit, Selection::LoadKit];
        }
        let t = g - 4;
        let mut leaves = vec![Selection::Instrument(t), Selection::GridEdit(t)];
        match self.params.tracks[t].instrument.load(Ordering::Relaxed) {
            1 => {
                leaves.push(Selection::PlaitsEngine(t));
                leaves.push(Selection::PlaitsHarmonics(t));
                leaves.push(Selection::PlaitsTimbre(t));
                leaves.push(Selection::Pitch(t));
                leaves.push(Selection::StepPitch(t));
                leaves.push(Selection::StepRolls(t));
                leaves.push(Selection::StepDelay(t));
                leaves.push(Selection::StepVelocity(t));
                leaves.push(Selection::StepAccent(t));
                leaves.push(Selection::StepFlam(t));
                leaves.push(Selection::StepProb(t));
                leaves.push(Selection::Decay(t));
            }
            2 => {
                leaves.push(Selection::SamplePack(t));
                leaves.push(Selection::SampleType(t));
                leaves.push(Selection::SampleFile(t));
                leaves.push(Selection::Pitch(t));
                leaves.push(Selection::StepPitch(t));
                leaves.push(Selection::StepRolls(t));
                leaves.push(Selection::StepDelay(t));
                leaves.push(Selection::StepVelocity(t));
                leaves.push(Selection::StepAccent(t));
                leaves.push(Selection::StepFlam(t));
                leaves.push(Selection::StepProb(t));
            }
            3 => {
                leaves.push(Selection::Plays(t));
                leaves.extend((0..self.track_routes[t].settings().len()).map(|i| Selection::InstSetting(t, i)));
                leaves.push(Selection::Pitch(t));
                leaves.push(Selection::StepPitch(t));
                leaves.push(Selection::StepRolls(t));
                leaves.push(Selection::StepDelay(t));
                leaves.push(Selection::StepVelocity(t));
                leaves.push(Selection::StepAccent(t));
                leaves.push(Selection::StepFlam(t));
                leaves.push(Selection::StepProb(t));
                leaves.push(Selection::Decay(t));
            }
            _ => {
                leaves.push(Selection::DrumKind(t));
                leaves.push(Selection::Pitch(t));
                leaves.push(Selection::StepPitch(t));
                leaves.push(Selection::StepRolls(t));
                leaves.push(Selection::StepDelay(t));
                leaves.push(Selection::StepVelocity(t));
                leaves.push(Selection::StepAccent(t));
                leaves.push(Selection::StepFlam(t));
                leaves.push(Selection::StepProb(t));
                leaves.push(Selection::Decay(t));
            }
        }
        leaves.push(Selection::Length(t));
        leaves.push(Selection::TrackRate(t));
        leaves.push(Selection::Volume(t));
        leaves.push(Selection::Probability(t));
        leaves.push(Selection::Accent(t));
        leaves.push(Selection::Mute(t));
        leaves.push(Selection::Solo(t));
        leaves.push(Selection::RandomizePattern(t));
        leaves.push(Selection::ClearPattern(t));
        leaves
    }

    fn visible_rows(&self) -> Vec<Row> {
        self.rows_with_groups(&self.expanded)
    }
    fn rows_with_groups(&self, expanded: &[bool]) -> Vec<Row> {
        let mut rows = Vec::new();
        for g in 0..NUM_GROUPS {
            rows.push(Row::Group(g));
            if expanded[g] {
                for sel in self.group_leaves(g) {
                    rows.push(Row::Leaf(sel));
                }
            }
        }
        rows
    }
    fn controller_entries(&self) -> Vec<(usize, Selection)> {
        let mut group = 0;
        self.rows_with_groups(&vec![true; self.expanded.len()])
            .into_iter()
            .filter_map(|r| match r {
                Row::Group(g) => {
                    group = g;
                    None
                }
                Row::Leaf(sel) => Some((group, sel)),
            })
            .collect()
    }

    fn current_track(&self, rows: &[Row]) -> usize {
        // On the play view the menu isn't being browsed, so its cursor
        // can't be what picks the track: D-pad up/down sets `last_track`
        // directly (see `C_TRACK`).
        if !self.kit.menu {
            return self.last_track;
        }
        match rows.get(self.list.selected) {
            Some(Row::Group(g)) if *g >= 4 => *g - 4,
            Some(Row::Leaf(sel)) => sel.track().unwrap_or(self.last_track),
            _ => self.last_track,
        }
    }

    fn leaf_name(&self, sel: Selection) -> String {
        match sel {
            Selection::Running => "Running".into(),
            Selection::Bpm => "BPM".into(),
            Selection::Swing => "Swing".into(),
            Selection::Subdivision => "Subdivision".into(),
            Selection::Humanize => "Humanize".into(),
            Selection::Instrument(_) => "Instrument".into(),
            Selection::GridEdit(_) => "Grid Edit".into(),
            Selection::DrumKind(_) => "Kind".into(),
            Selection::PlaitsEngine(_) => "Engine".into(),
            Selection::PlaitsHarmonics(_) => "Harmonics".into(),
            Selection::PlaitsTimbre(_) => "Timbre".into(),
            Selection::SamplePack(_) => "Pack".into(),
            Selection::SampleType(_) => "Type".into(),
            Selection::SampleFile(_) => "Sample".into(),
            Selection::Pitch(_) => "Pitch".into(),
            Selection::StepPitch(t) => format!("Step {} Pitch", self.last_touched_step[t] + 1),
            Selection::StepRolls(t) => format!("Step {} Rolls", self.last_touched_step[t] + 1),
            Selection::StepDelay(t) => format!("Step {} Delay", self.last_touched_step[t] + 1),
            Selection::StepVelocity(t) => format!("Step {} Velocity", self.last_touched_step[t] + 1),
            Selection::StepAccent(t) => format!("Step {} Accent", self.last_touched_step[t] + 1),
            Selection::StepFlam(t) => format!("Step {} Flam", self.last_touched_step[t] + 1),
            Selection::StepProb(t) => format!("Step {} Chance", self.last_touched_step[t] + 1),
            Selection::Accent(_t) => "Accent Amount".into(),
            Selection::Decay(t) => if self.params.tracks[t].instrument.load(Ordering::Relaxed) == INSTRUMENT_EXTERNAL { "Gate".into() } else { "Decay".into() },
            Selection::Plays(_) => "Plays".into(),
            Selection::InstSetting(t, i) => format!("  {}", self.track_routes[t].settings().get(i).map_or(String::new(), |x| x.label.clone())),
            Selection::Volume(_) => "Volume".into(),
            Selection::Probability(_) => "Probability".into(),
            Selection::Mute(_) => "Mute".into(),
            Selection::Solo(_) => "Solo".into(),
            Selection::Length(_) => "Length".into(),
            Selection::TrackRate(_) => "Rate".into(),
            Selection::RandomizePattern(_) => "Randomize Pattern".into(),
            Selection::ClearPattern(_) => "Clear Pattern".into(),
            Selection::Pattern => "Pattern".into(),
            Selection::SongMode => "Song Mode".into(),
            Selection::SongLength => "Song Length".into(),
            Selection::SongSlotPattern(s) => format!("Slot {} Pattern", s + 1),
            Selection::SongSlotRepeats(s) => format!("Slot {} Repeats", s + 1),
            Selection::PadPerform => "Pad Perform".into(),
            Selection::PadFile => format!("Pad {} Sample", self.last_touched_pad + 1),
            Selection::PadStart => format!("Pad {} Chop Start", self.last_touched_pad + 1),
            Selection::PadEnd => format!("Pad {} Chop End", self.last_touched_pad + 1),
            Selection::PadVolume => format!("Pad {} Volume", self.last_touched_pad + 1),
            Selection::AutoChopToPads => "Auto-Chop To 16 Pads".into(),
            Selection::FillBankFromHere => "Fill Bank From Here".into(),
            Selection::KitSlot => "Kit".into(),
            Selection::SaveKit => "Save Kit".into(),
            Selection::LoadKit => "Load Kit".into(),
        }
    }

    fn leaf_value(&self, sel: Selection) -> String {
        match sel {
            Selection::Running => {
                if self.params.running.load(Ordering::Relaxed) { "running".into() } else { "stopped".into() }
            }
            Selection::Bpm => format!("{:.0}", self.params.bpm.get()),
            Selection::Swing => format!("{:.2}", self.params.swing.get()),
            Selection::Subdivision => {
                let idx = self.params.subdivision.load(Ordering::Relaxed) % SUBDIVISIONS.len();
                SUBDIVISIONS[idx].0.to_string()
            }
            Selection::Humanize => format!("{:.0}%", self.params.humanize.get() * 100.0),
            Selection::Instrument(t) => {
                let idx = self.params.tracks[t].instrument.load(Ordering::Relaxed) as usize % INSTRUMENT_NAMES.len();
                INSTRUMENT_NAMES[idx].to_string()
            }
            Selection::GridEdit(t) => {
                if self.grid_edit_track == Some(t) { "ON -- SELECT to exit".into() } else { "off".into() }
            }
            Selection::DrumKind(t) => {
                let idx = self.params.tracks[t].drum_kind.load(Ordering::Relaxed) as usize % DRUM_KIND_NAMES.len();
                DRUM_KIND_NAMES[idx].to_string()
            }
            Selection::PlaitsEngine(t) => {
                let idx = self.params.tracks[t].plaits_engine.load(Ordering::Relaxed) as usize % ENGINE_NAMES.len();
                ENGINE_NAMES[idx].to_string()
            }
            Selection::PlaitsHarmonics(t) => format!("{:.2}", self.params.tracks[t].plaits_harmonics.get()),
            Selection::PlaitsTimbre(t) => format!("{:.2}", self.params.tracks[t].plaits_timbre.get()),
            Selection::SamplePack(t) => {
                let idx = self.params.tracks[t].sample_pack.load(Ordering::Relaxed);
                match self.params.sample_packs.get(idx) {
                    Some(pack) => truncate_display(&pack.name, 18),
                    None => "(none found)".into(),
                }
            }
            Selection::SampleType(t) => {
                let packs = &self.params.sample_packs;
                let pack_idx = self.params.tracks[t].sample_pack.load(Ordering::Relaxed);
                let type_idx = self.params.tracks[t].sample_type.load(Ordering::Relaxed);
                match packs.get(pack_idx).and_then(|p| p.types.get(type_idx)) {
                    Some(ty) => truncate_display(&ty.name, 18),
                    None => "(none found)".into(),
                }
            }
            Selection::SampleFile(t) => {
                let packs = &self.params.sample_packs;
                let pack_idx = self.params.tracks[t].sample_pack.load(Ordering::Relaxed);
                let type_idx = self.params.tracks[t].sample_type.load(Ordering::Relaxed);
                let file_idx = self.params.tracks[t].sample_file.load(Ordering::Relaxed);
                match resolve_sample(packs, pack_idx, type_idx, file_idx).and_then(|i| self.params.samples.get(i)) {
                    Some(slot) => truncate_display(&slot.name, 18),
                    None => "(none found)".into(),
                }
            }
            Selection::Pitch(t) => format!("{:+}", self.params.tracks[t].pitch.load(Ordering::Relaxed)),
            Selection::StepPitch(t) => {
                format!("{:+}", self.params.tracks[t].step_pitch[self.last_touched_step[t]].load(Ordering::Relaxed))
            }
            Selection::StepRolls(t) => {
                format!("{}x", self.params.tracks[t].step_rolls[self.last_touched_step[t]].load(Ordering::Relaxed))
            }
            Selection::StepDelay(t) => {
                format!("{:.0}%", self.params.tracks[t].step_delay[self.last_touched_step[t]].get() * 100.0)
            }
            Selection::Decay(t) => format!("{:.2}", self.params.tracks[t].decay.get()),
            Selection::Plays(t) => self.track_routes[t].label(),
            Selection::InstSetting(t, i) => self.track_routes[t].settings().get(i).map_or(String::new(), |x| x.value.clone()),
            Selection::Volume(t) => format!("{:.2}", self.params.tracks[t].volume.get()),
            Selection::Probability(t) => format!("{:.0}%", self.params.tracks[t].probability.get() * 100.0),
            Selection::StepVelocity(t) => format!("{:.0}%", self.params.tracks[t].step_vel[self.last_touched_step[t]].get() * 100.0),
            Selection::StepAccent(t) => if self.params.tracks[t].step_accent[self.last_touched_step[t]].load(Ordering::Relaxed) { "ON".into() } else { "off".into() },
            Selection::StepFlam(t) => {
                let f = self.params.tracks[t].step_flam[self.last_touched_step[t]].get();
                if f <= 0.0 { "off".into() } else { format!("{:.0} ms", (MIN_FLAM_S + f * (MAX_FLAM_S - MIN_FLAM_S)) * 1000.0) }
            }
            Selection::StepProb(t) => format!("{:.0}%", self.params.tracks[t].step_prob[self.last_touched_step[t]].get() * 100.0),
            Selection::Accent(t) => format!("+{:.0}%", self.params.tracks[t].accent.get() * 100.0),
            Selection::Mute(t) => {
                if self.params.tracks[t].mute.load(Ordering::Relaxed) { "MUTED".into() } else { "on".into() }
            }
            Selection::Solo(t) => {
                if self.params.tracks[t].solo.load(Ordering::Relaxed) { "SOLO".into() } else { "off".into() }
            }
            Selection::Length(t) => format!("{} steps", self.params.tracks[t].length.load(Ordering::Relaxed)),
            Selection::TrackRate(t) => {
                let div = self.params.tracks[t].rate_div.load(Ordering::Relaxed);
                TRACK_RATES.iter().find(|(_, d)| *d == div).map(|(name, _)| name.to_string()).unwrap_or_else(|| format!("{div}x"))
            }
            Selection::RandomizePattern(_) => "hold SELECT".into(),
            Selection::ClearPattern(_) => "hold SELECT".into(),
            Selection::Pattern => format!("{}", self.params.current_pattern.load(Ordering::Relaxed) + 1),
            Selection::SongMode => {
                if self.params.song_mode.load(Ordering::Relaxed) { "ON".into() } else { "off".into() }
            }
            Selection::SongLength => format!("{} slots", self.params.song_length.load(Ordering::Relaxed)),
            Selection::SongSlotPattern(s) => format!("Pattern {}", self.params.song_slot_pattern[s].load(Ordering::Relaxed) + 1),
            Selection::SongSlotRepeats(s) => format!("{}x", self.params.song_slot_repeats[s].load(Ordering::Relaxed)),
            Selection::PadPerform => {
                if self.pad_perform { "ON -- SELECT to exit".into() } else { "off".into() }
            }
            Selection::PadFile => match self.resolved_pad_sample(self.last_touched_pad).and_then(|i| self.params.samples.get(i)) {
                Some(slot) => truncate_display(&slot.name, 18),
                None => "(empty)".into(),
            },
            Selection::PadStart => format!("{:.0}%", self.params.pad_start[self.last_touched_pad].get() * 100.0),
            Selection::PadEnd => format!("{:.0}%", self.params.pad_end[self.last_touched_pad].get() * 100.0),
            Selection::PadVolume => format!("{:.2}", self.params.pad_volume[self.last_touched_pad].get()),
            Selection::AutoChopToPads => "hold SELECT".into(),
            Selection::FillBankFromHere => "hold SELECT".into(),
            Selection::KitSlot => format!("{}", self.params.kit_slot.load(Ordering::Relaxed) + 1),
            Selection::SaveKit => "hold SELECT".into(),
            Selection::LoadKit => "hold SELECT".into(),
        }
    }

    fn group_summary(&self, g: usize) -> String {
        if g == 0 {
            return format!("{:.0} BPM, pattern {}", self.params.bpm.get(), self.params.current_pattern.load(Ordering::Relaxed) + 1);
        }
        if g == 1 {
            return if self.params.song_mode.load(Ordering::Relaxed) {
                format!("ON, slot {}/{}", self.params.song_pos.load(Ordering::Relaxed) + 1, self.params.song_length.load(Ordering::Relaxed))
            } else {
                "off".into()
            };
        }
        if g == 2 {
            let loaded = (0..NUM_PADS).filter(|&p| self.pad_resolves(p)).count();
            return if self.pad_perform { format!("ON, {loaded}/{NUM_PADS} loaded") } else { format!("{loaded}/{NUM_PADS} loaded") };
        }
        if g == 3 {
            return format!("slot {}", self.params.kit_slot.load(Ordering::Relaxed) + 1);
        }
        let t = g - 4;
        let inst_idx = self.params.tracks[t].instrument.load(Ordering::Relaxed) as usize % INSTRUMENT_NAMES.len();
        let detail = match inst_idx {
            3 => self.track_routes[t].label(),
            1 => self.leaf_value(Selection::PlaitsEngine(t)),
            2 => self.leaf_value(Selection::SampleFile(t)),
            _ => self.leaf_value(Selection::DrumKind(t)),
        };
        // Deliberately compact tags (`[S]`/`[M]`, no parens, no
        // "steps") -- this row's text is competing with `grid_x`'s
        // step grid for the same screen width once
        // `paramlist::TEXT_SCALE` is applied, and a real sample/
        // engine/drum-kit name plus every modifier stacked at once
        // was enough to run past it (see `list_text_never_reaches_
        // the_step_grid`).
        let prob = self.params.tracks[t].probability.get();
        let detail = if prob < 0.999 { format!("{detail} {:.0}%", prob * 100.0) } else { detail };
        let detail = if self.params.tracks[t].solo.load(Ordering::Relaxed) {
            format!("{detail} [S]")
        } else if self.params.tracks[t].mute.load(Ordering::Relaxed) {
            format!("{detail} [M]")
        } else {
            detail
        };
        let len = self.params.tracks[t].length.load(Ordering::Relaxed);
        let detail = if len != NUM_STEPS { format!("{detail} {len}st") } else { detail };
        let rate_div = self.params.tracks[t].rate_div.load(Ordering::Relaxed);
        if rate_div != TRACK_RATES[DEFAULT_TRACK_RATE_INDEX].1 { format!("{detail} {rate_div}x") } else { detail }
    }

    /// Decodes whichever sample a track's Pack/Type/File selection
    /// now resolves to, on this (UI) thread rather than the audio
    /// thread -- called right after that selection changes, so
    /// browsing to a sample is usually what pays its one-time decode
    /// cost, not that track's next trigger. Harmless no-op once
    /// cached (see `SampleSlot::decoded`), and if nothing resolves
    /// yet (e.g. no packs found) there's simply nothing to warm.
    fn warm_selected_sample(&self, t: usize) {
        let pack_idx = self.params.tracks[t].sample_pack.load(Ordering::Relaxed);
        let type_idx = self.params.tracks[t].sample_type.load(Ordering::Relaxed);
        let file_idx = self.params.tracks[t].sample_file.load(Ordering::Relaxed);
        if let Some(slot) =
            resolve_sample(&self.params.sample_packs, pack_idx, type_idx, file_idx).and_then(|i| self.params.samples.get(i))
        {
            slot.decoded();
        }
    }

    /// The flat sample index pad `p` is currently assigned, if any --
    /// `Params::pad_sample`'s `NO_SOURCE` sentinel resolves to `None`
    /// the same way an unpatched `Selection::Source` does elsewhere.
    fn resolved_pad_sample(&self, p: usize) -> Option<usize> {
        let idx = self.params.pad_sample[p].load(Ordering::Relaxed);
        if idx == crate::audio_bus::NO_SOURCE { None } else { Some(idx) }
    }

    /// Steps pad `p`'s sample by one, through every real sample this
    /// build found plus an "empty" position -- the exact same
    /// symmetric, both-directions "real options + one None" cycling
    /// every `Selection::Source` picker in this codebase already uses
    /// (see `crate::audio_bus::cycle_source`), just walking
    /// `Params::samples` instead of an `AudioBus`.
    fn cycle_pad_sample(&self, p: usize, step: i32) {
        if step == 0 {
            return;
        }
        let cur = self.params.pad_sample[p].load(Ordering::Relaxed);
        let next = crate::audio_bus::cycle_source(cur, step, self.params.samples.len());
        self.params.pad_sample[p].store(next, Ordering::Relaxed);
        self.warm_selected_pad_sample(p);
    }

    fn pad_resolves(&self, p: usize) -> bool {
        self.resolved_pad_sample(p).is_some()
    }

    fn warm_selected_pad_sample(&self, p: usize) {
        if let Some(slot) = self.resolved_pad_sample(p).and_then(|i| self.params.samples.get(i)) {
            slot.decoded();
        }
    }

    fn edit(&mut self, sel: Selection, delta: i32) {
        if delta == 0 {
            return;
        }
        let sensitivity = self.sensitivity.get();
        let step = delta.signum();
        match sel {
            Selection::Running => self.params.running.store(delta > 0, Ordering::Relaxed),
            Selection::Bpm => {
                let next = (self.params.bpm.get() + accelerate(delta) * sensitivity * 2.0).clamp(MIN_BPM, MAX_BPM);
                self.params.bpm.set(next);
            }
            Selection::Swing => {
                let next = (self.params.swing.get() + accelerate(delta) * sensitivity * 0.05).clamp(0.0, MAX_SWING);
                self.params.swing.set(next);
            }
            Selection::Subdivision => {
                let cur = self.params.subdivision.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(SUBDIVISIONS.len() as i32);
                self.params.subdivision.store(next as usize, Ordering::Relaxed);
            }
            Selection::Humanize => bump(&self.params.humanize, delta, sensitivity),
            Selection::Instrument(t) => {
                let cur = self.params.tracks[t].instrument.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(INSTRUMENT_NAMES.len() as i32);
                self.params.tracks[t].instrument.store(next as u32, Ordering::Relaxed);
            }
            Selection::GridEdit(t) => self.grid_edit_track = if delta > 0 { Some(t) } else { None },
            Selection::DrumKind(t) => {
                let cur = self.params.tracks[t].drum_kind.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(DRUM_KIND_NAMES.len() as i32);
                self.params.tracks[t].drum_kind.store(next as u32, Ordering::Relaxed);
            }
            Selection::PlaitsEngine(t) => {
                let cur = self.params.tracks[t].plaits_engine.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(NUM_ENGINES as i32);
                self.params.tracks[t].plaits_engine.store(next as u32, Ordering::Relaxed);
            }
            Selection::PlaitsHarmonics(t) => bump(&self.params.tracks[t].plaits_harmonics, delta, sensitivity),
            Selection::PlaitsTimbre(t) => bump(&self.params.tracks[t].plaits_timbre, delta, sensitivity),
            Selection::SamplePack(t) => {
                let n = self.params.sample_packs.len();
                if n > 0 {
                    let cur = self.params.tracks[t].sample_pack.load(Ordering::Relaxed) as i32;
                    let next = (cur + step).rem_euclid(n as i32);
                    self.params.tracks[t].sample_pack.store(next as usize, Ordering::Relaxed);
                    // Changing pack can invalidate the current type/file
                    // position (a different pack has different types).
                    self.params.tracks[t].sample_type.store(0, Ordering::Relaxed);
                    self.params.tracks[t].sample_file.store(0, Ordering::Relaxed);
                    self.warm_selected_sample(t);
                }
            }
            Selection::SampleType(t) => {
                let pack_idx = self.params.tracks[t].sample_pack.load(Ordering::Relaxed);
                let n = self.params.sample_packs.get(pack_idx).map(|p| p.types.len()).unwrap_or(0);
                if n > 0 {
                    let cur = self.params.tracks[t].sample_type.load(Ordering::Relaxed) as i32;
                    let next = (cur + step).rem_euclid(n as i32);
                    self.params.tracks[t].sample_type.store(next as usize, Ordering::Relaxed);
                    self.params.tracks[t].sample_file.store(0, Ordering::Relaxed);
                    self.warm_selected_sample(t);
                }
            }
            Selection::SampleFile(t) => {
                let pack_idx = self.params.tracks[t].sample_pack.load(Ordering::Relaxed);
                let type_idx = self.params.tracks[t].sample_type.load(Ordering::Relaxed);
                let n = self
                    .params
                    .sample_packs
                    .get(pack_idx)
                    .and_then(|p| p.types.get(type_idx))
                    .map(|t| t.sample_indices.len())
                    .unwrap_or(0);
                if n > 0 {
                    let cur = self.params.tracks[t].sample_file.load(Ordering::Relaxed) as i32;
                    let next = (cur + step).rem_euclid(n as i32);
                    self.params.tracks[t].sample_file.store(next as usize, Ordering::Relaxed);
                    self.warm_selected_sample(t);
                }
            }
            Selection::Pitch(t) => {
                let cur = self.params.tracks[t].pitch.load(Ordering::Relaxed);
                self.params.tracks[t].pitch.store(cur + step, Ordering::Relaxed);
            }
            Selection::StepPitch(t) => {
                let s = self.last_touched_step[t];
                let cur = self.params.tracks[t].step_pitch[s].load(Ordering::Relaxed);
                self.params.tracks[t].step_pitch[s].store(cur + step, Ordering::Relaxed);
            }
            Selection::StepRolls(t) => {
                let s = self.last_touched_step[t];
                let cur = self.params.tracks[t].step_rolls[s].load(Ordering::Relaxed) as i32;
                let next = (cur + step).clamp(MIN_ROLLS as i32, MAX_ROLLS as i32);
                self.params.tracks[t].step_rolls[s].store(next as u32, Ordering::Relaxed);
            }
            Selection::StepDelay(t) => {
                let s = self.last_touched_step[t];
                let next = (self.params.tracks[t].step_delay[s].get() + accelerate(delta) * sensitivity * 0.05 * MAX_STEP_DELAY_FRAC)
                    .clamp(0.0, MAX_STEP_DELAY_FRAC);
                self.params.tracks[t].step_delay[s].set(next);
            }
            Selection::Decay(t) => bump(&self.params.tracks[t].decay, delta, sensitivity),
            Selection::Plays(t) => self.track_routes[t].step(step),
            Selection::InstSetting(t, i) => self.track_routes[t].adjust(i, step),
            Selection::Volume(t) => bump(&self.params.tracks[t].volume, delta, sensitivity),
            Selection::Probability(t) => bump(&self.params.tracks[t].probability, delta, sensitivity),
            Selection::StepVelocity(t) => {
                let v = &self.params.tracks[t].step_vel[self.last_touched_step[t]];
                v.set((v.get() + accelerate(delta) * sensitivity * 0.05).clamp(MIN_STEP_VELOCITY, 1.0));
            }
            Selection::StepAccent(t) => self.params.tracks[t].step_accent[self.last_touched_step[t]].store(delta > 0, Ordering::Relaxed),
            Selection::StepFlam(t) => {
                let v = &self.params.tracks[t].step_flam[self.last_touched_step[t]];
                v.set((v.get() + accelerate(delta) * sensitivity * 0.05).clamp(0.0, 1.0));
            }
            Selection::StepProb(t) => {
                let v = &self.params.tracks[t].step_prob[self.last_touched_step[t]];
                v.set((v.get() + accelerate(delta) * sensitivity * 0.05).clamp(0.0, 1.0));
            }
            Selection::Accent(t) => bump(&self.params.tracks[t].accent, delta, sensitivity),
            Selection::Mute(t) => self.params.tracks[t].mute.store(delta > 0, Ordering::Relaxed),
            Selection::Solo(t) => self.params.tracks[t].solo.store(delta > 0, Ordering::Relaxed),
            Selection::Length(t) => {
                let cur = self.params.tracks[t].length.load(Ordering::Relaxed) as i32;
                let next = (cur + step).clamp(1, NUM_STEPS as i32);
                self.params.tracks[t].length.store(next as usize, Ordering::Relaxed);
            }
            Selection::TrackRate(t) => {
                let cur_div = self.params.tracks[t].rate_div.load(Ordering::Relaxed);
                let cur_idx = TRACK_RATES.iter().position(|(_, d)| *d == cur_div).unwrap_or(DEFAULT_TRACK_RATE_INDEX) as i32;
                let next_idx = (cur_idx + step).rem_euclid(TRACK_RATES.len() as i32) as usize;
                self.params.tracks[t].rate_div.store(TRACK_RATES[next_idx].1, Ordering::Relaxed);
            }
            Selection::RandomizePattern(_) | Selection::ClearPattern(_) => {} // press-only, see `reset`
            Selection::Pattern => {
                let cur = self.params.current_pattern.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(NUM_PATTERNS as i32) as usize;
                switch_pattern(&self.params, next);
            }
            Selection::SongMode => self.params.song_mode.store(delta > 0, Ordering::Relaxed),
            Selection::SongLength => {
                let cur = self.params.song_length.load(Ordering::Relaxed) as i32;
                let next = (cur + step).clamp(1, NUM_SONG_SLOTS as i32);
                self.params.song_length.store(next as usize, Ordering::Relaxed);
            }
            Selection::SongSlotPattern(s) => {
                let cur = self.params.song_slot_pattern[s].load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(NUM_PATTERNS as i32);
                self.params.song_slot_pattern[s].store(next as usize, Ordering::Relaxed);
            }
            Selection::SongSlotRepeats(s) => {
                let cur = self.params.song_slot_repeats[s].load(Ordering::Relaxed) as i32;
                let next = (cur + step).clamp(1, 32);
                self.params.song_slot_repeats[s].store(next as usize, Ordering::Relaxed);
            }
            Selection::PadPerform => self.pad_perform = delta > 0,
            Selection::PadFile => self.cycle_pad_sample(self.last_touched_pad, step),
            Selection::PadStart => {
                let p = self.last_touched_pad;
                let next = (self.params.pad_start[p].get() + accelerate(delta) * sensitivity * 0.05).clamp(0.0, 1.0);
                self.params.pad_start[p].set(next);
            }
            Selection::PadEnd => {
                let p = self.last_touched_pad;
                let next = (self.params.pad_end[p].get() + accelerate(delta) * sensitivity * 0.05).clamp(0.0, 1.0);
                self.params.pad_end[p].set(next);
            }
            Selection::PadVolume => bump(&self.params.pad_volume[self.last_touched_pad], delta, sensitivity),
            Selection::AutoChopToPads | Selection::FillBankFromHere | Selection::SaveKit | Selection::LoadKit => {} // press-only, see `reset`
            Selection::KitSlot => {
                let cur = self.params.kit_slot.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(NUM_KITS as i32);
                self.params.kit_slot.store(next as usize, Ordering::Relaxed);
            }
        }
    }

    /// Slices whichever sample is on `last_touched_pad` into `NUM_PADS`
    /// equal parts and assigns that same sample to every pad, one
    /// slice each -- the "Chop-N-Slice" idiom real MPCs offer, minus
    /// transient detection (equal division only). Silently does
    /// nothing if the focused pad has no sample resolved yet.
    fn auto_chop_to_pads(&mut self) {
        let Some(sample_idx) = self.resolved_pad_sample(self.last_touched_pad) else { return };
        for p in 0..NUM_PADS {
            self.params.pad_sample[p].store(sample_idx, Ordering::Relaxed);
            self.params.pad_start[p].set(p as f32 / NUM_PADS as f32);
            self.params.pad_end[p].set((p + 1) as f32 / NUM_PADS as f32);
        }
    }

    /// Spreads 16 consecutive samples across the whole pad bank in
    /// order, each at full length -- see `Selection::FillBankFromHere`.
    /// Wraps around `Params::samples` if there are fewer than 16 of
    /// them left from the starting point. Silently does nothing if
    /// there are no samples at all (nothing to spread).
    fn fill_bank_from_here(&mut self) {
        let n = self.params.samples.len();
        if n == 0 {
            return;
        }
        let start = self.resolved_pad_sample(self.last_touched_pad).unwrap_or(0);
        for p in 0..NUM_PADS {
            self.params.pad_sample[p].store((start + p) % n, Ordering::Relaxed);
            self.params.pad_start[p].set(0.0);
            self.params.pad_end[p].set(1.0);
        }
    }

    /// Writes the live pad bank to `Params::kit_slot`'s file --
    /// creates `kits/` on first use. Failure (a read-only disk, say)
    /// is logged, not fatal -- same "never let a save/load action take
    /// down the app" convention `manifest.rs`'s own TOML loading uses.
    /// Takes the kits directory explicitly (rather than always using
    /// `KITS_DIR`) purely so tests can point it at a scratch directory
    /// instead of writing into the real project's `kits/` folder --
    /// `save_kit`/`load_kit` are what real code calls.
    fn save_kit_to(&self, dir: &Path) {
        let pads: Vec<KitPad> = (0..NUM_PADS)
            .map(|p| KitPad {
                sample: self.resolved_pad_sample(p).and_then(|i| self.params.samples.get(i)).map(|s| s.name.clone()),
                start: self.params.pad_start[p].get(),
                end: self.params.pad_end[p].get(),
                volume: self.params.pad_volume[p].get(),
            })
            .collect();
        let kit = Kit { pads };
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("sequencer: couldn't create {}: {e}", dir.display());
            return;
        }
        let path = kit_path(dir, self.params.kit_slot.load(Ordering::Relaxed));
        match toml::to_string_pretty(&kit) {
            Ok(text) => {
                if let Err(e) = std::fs::write(&path, text) {
                    eprintln!("sequencer: couldn't save {}: {e}", path.display());
                }
            }
            Err(e) => eprintln!("sequencer: couldn't serialize kit: {e}"),
        }
    }

    fn save_kit(&self) {
        self.save_kit_to(Path::new(KITS_DIR));
    }

    /// Loads `Params::kit_slot`'s file over the live pad bank. A slot
    /// that's never been saved (no file yet), or a sample name the
    /// current library no longer has, degrades to an empty pad rather
    /// than erroring -- the same "fail closed, not fatal" convention
    /// `resolve_sample`'s own out-of-range handling uses. See
    /// `save_kit_to` for why `dir` is a parameter.
    fn load_kit_from(&self, dir: &Path) {
        let path = kit_path(dir, self.params.kit_slot.load(Ordering::Relaxed));
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("sequencer: couldn't load {}: {e}", path.display());
                return;
            }
        };
        let kit: Kit = match toml::from_str(&text) {
            Ok(kit) => kit,
            Err(e) => {
                eprintln!("sequencer: couldn't parse {}: {e}", path.display());
                return;
            }
        };
        for (p, pad) in kit.pads.iter().take(NUM_PADS).enumerate() {
            let sample_idx = pad
                .sample
                .as_deref()
                .and_then(|name| self.params.samples.iter().position(|s| s.name == name))
                .unwrap_or(crate::audio_bus::NO_SOURCE);
            self.params.pad_sample[p].store(sample_idx, Ordering::Relaxed);
            self.params.pad_start[p].set(pad.start);
            self.params.pad_end[p].set(pad.end);
            self.params.pad_volume[p].set(pad.volume);
            if sample_idx != crate::audio_bus::NO_SOURCE {
                self.warm_selected_pad_sample(p);
            }
        }
    }

    fn load_kit(&self) {
        self.load_kit_from(Path::new(KITS_DIR));
    }

    fn reset(&mut self, sel: Selection) {
        match sel {
            Selection::Running => {} // no sensible single default -- same convention Anemone/Madness use
            Selection::Bpm => self.params.bpm.set(DEFAULT_BPM),
            Selection::Swing => self.params.swing.set(0.0),
            Selection::Subdivision => self.params.subdivision.store(DEFAULT_SUBDIVISION, Ordering::Relaxed),
            Selection::Humanize => self.params.humanize.set(0.0),
            Selection::PlaitsHarmonics(t) => self.params.tracks[t].plaits_harmonics.set(0.5),
            Selection::PlaitsTimbre(t) => self.params.tracks[t].plaits_timbre.set(0.5),
            Selection::Pitch(t) => self.params.tracks[t].pitch.store(0, Ordering::Relaxed),
            Selection::StepPitch(t) => self.params.tracks[t].step_pitch[self.last_touched_step[t]].store(0, Ordering::Relaxed),
            Selection::StepRolls(t) => self.params.tracks[t].step_rolls[self.last_touched_step[t]].store(DEFAULT_ROLLS, Ordering::Relaxed),
            Selection::StepDelay(t) => self.params.tracks[t].step_delay[self.last_touched_step[t]].set(0.0),
            Selection::Decay(t) => self.params.tracks[t].decay.set(0.5),
            Selection::Plays(t) => self.track_routes[t].reset(),
            Selection::InstSetting(..) => {}
            Selection::Volume(t) => self.params.tracks[t].volume.set(0.8),
            Selection::Probability(t) => self.params.tracks[t].probability.set(1.0),
            Selection::StepVelocity(t) => self.params.tracks[t].step_vel[self.last_touched_step[t]].set(1.0),
            Selection::StepAccent(t) => self.params.tracks[t].step_accent[self.last_touched_step[t]].store(false, Ordering::Relaxed),
            Selection::StepFlam(t) => self.params.tracks[t].step_flam[self.last_touched_step[t]].set(0.0),
            Selection::StepProb(t) => self.params.tracks[t].step_prob[self.last_touched_step[t]].set(1.0),
            Selection::Accent(t) => self.params.tracks[t].accent.set(DEFAULT_ACCENT),
            Selection::Mute(t) => self.params.tracks[t].mute.store(false, Ordering::Relaxed),
            Selection::Solo(t) => self.params.tracks[t].solo.store(false, Ordering::Relaxed),
            Selection::Length(t) => self.params.tracks[t].length.store(NUM_STEPS, Ordering::Relaxed),
            Selection::TrackRate(t) => self.params.tracks[t].rate_div.store(TRACK_RATES[DEFAULT_TRACK_RATE_INDEX].1, Ordering::Relaxed),
            Selection::RandomizePattern(t) => self.randomize_pattern(t),
            Selection::ClearPattern(t) => {
                for i in 0..NUM_STEPS {
                    self.params.tracks[t].steps[i].store(false, Ordering::Relaxed);
                }
            }
            Selection::GridEdit(_) => self.grid_edit_track = None,
            Selection::Pattern => switch_pattern(&self.params, 0),
            Selection::SongMode => self.params.song_mode.store(false, Ordering::Relaxed),
            Selection::SongLength => self.params.song_length.store(NUM_SONG_SLOTS, Ordering::Relaxed),
            Selection::SongSlotPattern(s) => self.params.song_slot_pattern[s].store(s % NUM_PATTERNS, Ordering::Relaxed),
            Selection::SongSlotRepeats(s) => self.params.song_slot_repeats[s].store(1, Ordering::Relaxed),
            Selection::PadPerform => self.pad_perform = false,
            Selection::PadStart => self.params.pad_start[self.last_touched_pad].set(0.0),
            Selection::PadEnd => self.params.pad_end[self.last_touched_pad].set(1.0),
            Selection::PadVolume => self.params.pad_volume[self.last_touched_pad].set(0.8),
            Selection::AutoChopToPads => self.auto_chop_to_pads(),
            Selection::FillBankFromHere => self.fill_bank_from_here(),
            Selection::KitSlot => self.params.kit_slot.store(0, Ordering::Relaxed),
            Selection::SaveKit => self.save_kit(),
            Selection::LoadKit => self.load_kit(),
            // No sensible single "default" to reset these to.
            Selection::Instrument(_)
            | Selection::DrumKind(_)
            | Selection::PlaitsEngine(_)
            | Selection::SamplePack(_)
            | Selection::SampleType(_)
            | Selection::SampleFile(_)
            | Selection::PadFile => {}
        }
    }

    /// Moves `last_touched_step[track]` by one step once enough knob1
    /// ticks have accumulated -- the exact same "accumulate until
    /// `nav_speed` ticks, then move one" algorithm `ParamList::navigate`
    /// uses for menu rows, just driving the focused grid step instead.
    fn nudge_focused_step(&mut self, track: usize, delta: i32) {
        if delta == 0 {
            return;
        }
        let ticks_per_step = (self.nav_speed.get() as i32).max(1);
        if (delta > 0 && self.grid_edit_accum < 0) || (delta < 0 && self.grid_edit_accum > 0) {
            self.grid_edit_accum = 0;
        }
        self.grid_edit_accum += delta.signum();
        if self.grid_edit_accum.abs() >= ticks_per_step {
            let cur = self.last_touched_step[track] as i32;
            let next = if self.grid_edit_accum > 0 { cur + 1 } else { cur - 1 };
            self.last_touched_step[track] = next.rem_euclid(NUM_STEPS as i32) as usize;
            self.grid_edit_accum = 0;
        }
    }

    /// Grid Edit mode's entire input handling, replacing the normal
    /// menu-navigation + grid-toggle `tick()` body while active (see
    /// `grid_edit_track`) -- knob1 scrolls which step is focused,
    /// knob2 sets that step's note, a grid press jumps focus straight
    /// to that pad and previews its sound (never toggling it on/off),
    /// and pressing knob1 exits back to the normal menu. This is the
    /// one thing on screen that isn't the usual browse/edit menu, so
    /// it gets its own method rather than being folded into `tick()`.
    fn tick_grid_edit(&mut self, track: usize, input: &Input) {
        self.nudge_focused_step(track, input.knob1);

        if input.knob2 != 0 {
            let s = self.last_touched_step[track];
            let step = input.knob2.signum();
            let cur = self.params.tracks[track].step_pitch[s].load(Ordering::Relaxed);
            self.params.tracks[track].step_pitch[s].store(cur + step, Ordering::Relaxed);
        }
        if input.knob2_press {
            let s = self.last_touched_step[track];
            self.params.tracks[track].step_pitch[s].store(0, Ordering::Relaxed);
        }
        if input.knob1_press {
            self.grid_edit_track = None;
        }

        for i in 0..16 {
            if input.grid[i] && !self.prev_grid[i] {
                self.last_touched_step[track] = i;
                self.params.audition_step[track].store(i, Ordering::Relaxed);
                self.params.audition_pending[track].store(true, Ordering::Relaxed);
            }
        }
        self.prev_grid = input.grid;
    }

    /// Pad Perform mode's entire input handling, replacing the normal
    /// menu-navigation + grid-toggle `tick()` body while active (see
    /// `pad_perform`) -- every pad press both focuses that pad (for
    /// the Sample/Start/End/Volume leaves) and triggers it live,
    /// immediately, independent of the step sequencer's transport.
    /// Knobs still browse/edit the menu as normal (unlike Grid Edit,
    /// which repurposes them) -- with one addition: whenever the menu
    /// is sitting on a Group row rather than a specific leaf, knob2
    /// directly cycles the focused pad's sample instead of doing
    /// nothing. That's the fast setup path this mode exists for --
    /// enter Pad Perform, press a pad, turn knob2, done, with never
    /// having to open a menu at all; drilling into the Pads group's
    /// own leaves is only needed for Start/End/Volume fine-tuning.
    fn tick_pad_perform(&mut self, input: &Input) {
        let rows = self.visible_rows();
        self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
        let current = rows.get(self.list.selected).copied();
        if input.knob1_press {
            if let Some(Row::Group(g)) = current {
                self.expanded[g] = true; // menus scroll, they don't collapse
            } else {
                self.pad_perform = false;
            }
        }
        match current {
            Some(Row::Leaf(sel)) => {
                self.edit(sel, input.knob2);
                if input.knob2_press {
                    self.reset(sel);
                }
            }
            Some(Row::Group(_)) => self.cycle_pad_sample(self.last_touched_pad, input.knob2),
            None => {}
        }

        for i in 0..NUM_PADS {
            if input.grid[i] && !self.prev_grid[i] {
                self.last_touched_pad = i;
                self.params.pad_pending[i].store(true, Ordering::Relaxed);
            }
        }
        self.prev_grid = input.grid;
    }
}

#[allow(dead_code)] // not used by the main binary
impl SequencerApp {
    /// Real, windowed `(name, value, is_group)` rows -- mirrors this
    /// app's own `draw()` row-building, exposed for an alternate
    /// renderer (a live Slint screen) instead of drawn.
    pub(crate) fn display_rows(&self) -> Vec<(String, String, bool)> {
        self.visible_rows()
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", self.group_name(*g)), self.group_summary(*g), true)
                }
                Row::Leaf(sel) => (self.leaf_name(*sel), self.leaf_value(*sel), false),
            })
            .collect()
    }

    pub(crate) fn selected_row(&self) -> usize {
        self.list.selected
    }

    /// `display_rows`, windowed to at most `visible` rows around the
    /// current selection -- see `ParamList::centered_scroll_window`. Returns
    /// `(window, selected_index_in_window, has_more_above,
    /// has_more_below)`.
    pub(crate) fn windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        let rows = self.display_rows();
        if rows.is_empty() || visible == 0 {
            return (rows, 0, false, false);
        }
        let (start, end) = self.list.centered_scroll_window(visible, rows.len());
        let window = rows[start..end].to_vec();
        (window, self.list.selected - start, start > 0, end < rows.len())
    }

    /// Whether `grid_edit_track` (per-step pitch editing) is currently
    /// active -- a live screen needs this to show the same "editing,
    /// not toggling" hint the real device's on-screen hint bar shows.
    pub(crate) fn grid_edit_active(&self) -> bool {
        self.grid_edit_track.is_some()
    }

    /// The real on-screen 4x4 step grid for whichever track is
    /// currently browsed -- same data `draw()`'s own grid sketch
    /// reads, exposed for an alternate renderer instead of drawn
    /// directly.
    pub(crate) fn step_grid_visual(&self) -> crate::app::SequencerExtra {
        let rows = self.visible_rows();
        let track = self.current_track(&rows);
        let rate_div = self.params.tracks[track].rate_div.load(Ordering::Relaxed).max(1);
        let rate_tag = if rate_div != 1 { format!(" ({rate_div}x rate)") } else { String::new() };
        let header = if self.pad_perform {
            format!("PAD PERFORM -- pad {} focused", self.last_touched_pad + 1)
        } else if self.grid_edit_track == Some(track) {
            format!("Track {} -- GRID EDIT: up/down pad, left/right note{rate_tag}", track + 1)
        } else {
            format!("Track {} -- grid edits this{rate_tag}", track + 1)
        };

        let track_len = self.params.tracks[track].length.load(Ordering::Relaxed).clamp(1, NUM_STEPS);
        let playhead_step = (self.params.pulse.load(Ordering::Relaxed) / rate_div) % track_len;
        let focused_step = self.last_touched_step[track];

        let steps = (0..16)
            .map(|i| {
                let active = self.params.tracks[track].steps[i].load(Ordering::Relaxed);
                let trimmed = i >= track_len;
                let is_playhead = i == playhead_step && !trimmed;
                let is_focused = i == focused_step;
                let step_pitch = self.params.tracks[track].step_pitch[i].load(Ordering::Relaxed);
                let rolls = self.params.tracks[track].step_rolls[i].load(Ordering::Relaxed);
                let mut label = format!("{}", i + 1);
                if step_pitch != 0 {
                    label.push_str(&format!(" {step_pitch:+}"));
                }
                if rolls > 1 {
                    label.push_str(&format!(" x{rolls}"));
                }
                let tr = &self.params.tracks[track];
                if tr.step_accent[i].load(Ordering::Relaxed) {
                    label.push('!');
                }
                if tr.step_flam[i].get() > 0.0 {
                    label.push_str(" fl");
                }
                let vel = tr.step_vel[i].get();
                if vel < 0.995 {
                    label.push_str(&format!(" v{:.0}", vel * 100.0));
                }
                let prob = tr.step_prob[i].get();
                if prob < 0.995 {
                    label.push_str(&format!(" {:.0}%", prob * 100.0));
                }
                (active, trimmed, is_playhead, is_focused, label)
            })
            .collect();

        let song_slots = (0..NUM_SONG_SLOTS)
            .map(|s| (self.params.song_slot_pattern[s].load(Ordering::Relaxed), self.params.song_slot_repeats[s].load(Ordering::Relaxed)))
            .collect();
        let pad_loaded = (0..NUM_PADS).map(|p| self.pad_resolves(p)).collect();

        crate::app::SequencerExtra {
            header,
            steps,
            current_pattern: self.params.current_pattern.load(Ordering::Relaxed),
            num_patterns: NUM_PATTERNS,
            song_mode: self.params.song_mode.load(Ordering::Relaxed),
            song_pos: self.params.song_pos.load(Ordering::Relaxed),
            song_length: self.params.song_length.load(Ordering::Relaxed),
            song_slots,
            pad_perform: self.pad_perform,
            last_touched_pad: self.last_touched_pad,
            pad_loaded,
        }
    }
}

impl SequencerApp {
    /// `pad_perform` and the kit's layer are one state seen two ways:
    /// the menu's Pad Perform row (or knob1 press leaving it) can change
    /// the flag, F2 changes the layer. On a kit layer (Controls/Moments)
    /// the pads aren't performing, so the flag is off there; turning it
    /// on from the menu jumps the pads to PAD.
    fn sync_pad_layer(&mut self) {
        let on_pad = self.kit.layer_label() == PAD_LAYER;
        if self.pad_perform && !on_pad {
            self.kit.set_native(LAYER_PAD);
        } else if !self.pad_perform && on_pad {
            self.kit.set_native(LAYER_STEP);
        }
    }

    /// The menu row behind a play-view control, for label/value/edit/
    /// reset -- the exact same code paths the menu uses. `None` for the
    /// track picker, which has no menu row (the menu picks the track by
    /// where its cursor is).
    fn kit_selection(&self, i: usize) -> Option<Selection> {
        let t = self.last_track;
        Some(match i {
            C_TEMPO => Selection::Bpm,
            C_SWING => Selection::Swing,
            C_LEVEL => Selection::Volume(t),
            C_DECAY => Selection::Decay(t),
            C_PROBABILITY => Selection::Probability(t),
            C_HUMANIZE => Selection::Humanize,
            C_HARMONICS => Selection::PlaitsHarmonics(t),
            C_TIMBRE => Selection::PlaitsTimbre(t),
            C_PATTERN => Selection::Pattern,
            C_STEP_PITCH => Selection::StepPitch(t),
            C_STEP_ROLLS => Selection::StepRolls(t),
            C_PITCH => Selection::Pitch(t),
            C_LENGTH => Selection::Length(t),
            C_MUTE => Selection::Mute(t),
            C_SOLO => Selection::Solo(t),
            _ => return None,
        })
    }

    /// Storage behind each control. Track, pattern and length live in
    /// `usize`s (no `Knob` variant), so `kit_norm`/`kit_set_norm` handle
    /// those three by hand.
    fn knob(&self, i: usize) -> Knob<'_> {
        let p = &self.params;
        let tr = &p.tracks[self.last_track];
        let s = self.last_touched_step[self.last_track];
        match i {
            C_TEMPO => Knob::F(&p.bpm, MIN_BPM, MAX_BPM),
            C_SWING => Knob::F(&p.swing, 0.0, MAX_SWING),
            C_LEVEL => Knob::F(&tr.volume, 0.0, 1.0),
            C_DECAY => Knob::F(&tr.decay, 0.0, 1.0),
            C_PROBABILITY => Knob::F(&tr.probability, 0.0, 1.0),
            C_HUMANIZE => Knob::F(&p.humanize, 0.0, 1.0),
            C_HARMONICS => Knob::F(&tr.plaits_harmonics, 0.0, 1.0),
            C_TIMBRE => Knob::F(&tr.plaits_timbre, 0.0, 1.0),
            C_STEP_PITCH => Knob::I(&tr.step_pitch[s], -PITCH_SPAN, PITCH_SPAN),
            C_STEP_ROLLS => Knob::UR(&tr.step_rolls[s], MIN_ROLLS, MAX_ROLLS),
            C_PITCH => Knob::I(&tr.pitch, -PITCH_SPAN, PITCH_SPAN),
            C_MUTE => Knob::B(&tr.mute),
            C_SOLO => Knob::B(&tr.solo),
            _ => Knob::None,
        }
    }

    /// The step-grid LED colours `grid_led_overlay` has always shown:
    /// green for a programmed step, red for the one actually sounding
    /// (playhead on an active step while running), off otherwise.
    fn step_pad_color(&self, i: usize) -> crate::led_output::PadColor {
        use crate::led_output::PadColor;
        let rows = self.visible_rows();
        let track = self.current_track(&rows);
        let track_len = self.params.tracks[track].length.load(Ordering::Relaxed).clamp(1, NUM_STEPS);
        let running = self.params.running.load(Ordering::Relaxed);
        let rate_div = self.params.tracks[track].rate_div.load(Ordering::Relaxed).max(1);
        let playhead_step = (self.params.pulse.load(Ordering::Relaxed) / rate_div) % track_len;
        let active = self.params.tracks[track].steps[i].load(Ordering::Relaxed);
        if !active {
            PadColor::Off
        } else if running && i == playhead_step {
            PadColor::Red
        } else {
            PadColor::Green
        }
    }

    /// The instrument detail a track's group row shows (kind, engine or
    /// sample name).
    fn instrument_detail(&self, t: usize) -> String {
        match self.params.tracks[t].instrument.load(Ordering::Relaxed) as usize % INSTRUMENT_NAMES.len() {
            3 => self.track_routes[t].label(),
            1 => self.leaf_value(Selection::PlaitsEngine(t)),
            2 => self.leaf_value(Selection::SampleFile(t)),
            _ => self.leaf_value(Selection::DrumKind(t)),
        }
    }
}

impl PlayHost for SequencerApp {
    fn kit_control_count(&self) -> usize {
        NUM_CONTROLS
    }
    fn kit_label(&self, i: usize) -> String {
        match i {
            C_TEMPO => "Tempo".into(),
            C_LEVEL => "Level".into(),
            C_TRACK => "Track".into(),
            C_HARMONICS => "Harmonics".into(),
            C_TIMBRE => "Timbre".into(),
            _ => self.kit_selection(i).map(|s| self.leaf_name(s)).unwrap_or_default(),
        }
    }
    fn kit_value(&self, i: usize) -> String {
        if i == C_TRACK {
            return format!("{} {}", self.last_track + 1, truncate_display(&self.instrument_detail(self.last_track), 10));
        }
        self.kit_selection(i).map(|s| self.leaf_value(s)).unwrap_or_default()
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        match i {
            // Deliberately no position: a moment shouldn't change which
            // track the pads are editing when it's recalled.
            C_TRACK => None,
            C_PATTERN => Some(self.params.current_pattern.load(Ordering::Relaxed).min(NUM_PATTERNS - 1) as f32 / (NUM_PATTERNS - 1) as f32),
            C_LENGTH => {
                let len = self.params.tracks[self.last_track].length.load(Ordering::Relaxed).clamp(1, NUM_STEPS);
                Some((len - 1) as f32 / (NUM_STEPS - 1) as f32)
            }
            _ => self.knob(i).norm(),
        }
    }
    fn kit_stepped(&self, i: usize) -> bool {
        matches!(i, C_TRACK | C_PATTERN | C_LENGTH) || self.knob(i).stepped()
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        if i == C_TRACK {
            if delta != 0 {
                self.last_track = (self.last_track as i32 + delta.signum()).rem_euclid(NUM_TRACKS as i32) as usize;
            }
            return;
        }
        if let Some(sel) = self.kit_selection(i) {
            self.edit(sel, delta);
        }
    }
    fn kit_reset(&mut self, i: usize) {
        if let Some(sel) = self.kit_selection(i) {
            self.reset(sel);
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match i {
            C_TRACK => {}
            // Through `switch_pattern`, so the outgoing pattern's live
            // steps are saved exactly as a menu change would.
            C_PATTERN => switch_pattern(&self.params, (v * (NUM_PATTERNS - 1) as f32).round() as usize),
            C_LENGTH => self.params.tracks[self.last_track].length.store(1 + (v * (NUM_STEPS - 1) as f32).round() as usize, Ordering::Relaxed),
            _ => self.knob(i).set(v),
        }
    }
    /// Moments keep the sound and the groove, not the pattern edits: a
    /// step's pitch/rolls belong to that step, and recalling them onto
    /// whichever step happens to be focused would scribble on the
    /// pattern.
    fn kit_snapshot(&self) -> serde_json::Value {
        serde_json::Value::Array(
            (0..NUM_CONTROLS)
                .map(|i| match (i, self.kit_norm(i)) {
                    (C_STEP_PITCH | C_STEP_ROLLS, _) | (_, None) => serde_json::Value::Null,
                    (_, Some(v)) => serde_json::json!(v),
                })
                .collect(),
        )
    }
    fn kit_line(&self) -> String {
        let t = self.last_track;
        if let Some(g) = self.grid_edit_track {
            return format!("T{} edit step {}", g + 1, self.last_touched_step[g] + 1);
        }
        if self.pad_perform {
            return format!("pad {}", self.last_touched_pad + 1);
        }
        let play = if self.params.running.load(Ordering::Relaxed) { ">" } else { "-" };
        format!("{play} T{} {}", t + 1, truncate_display(&self.instrument_detail(t), 8))
    }
    fn kit_pad_label(&self, layer: u8, pad: usize) -> String {
        if layer == LAYER_PAD {
            return match self.resolved_pad_sample(pad).and_then(|i| self.params.samples.get(i)) {
                Some(slot) => truncate_display(&slot.name, 6),
                None => format!("{}", pad + 1),
            };
        }
        // Steps are row-major on the pads, exactly like the on-screen
        // grid (step order has no low/high sense to flip for).
        let rows = self.visible_rows();
        let t = self.current_track(&rows);
        let sp = self.params.tracks[t].step_pitch[pad].load(Ordering::Relaxed);
        if sp != 0 { format!("{} {sp:+}", pad + 1) } else { format!("{}", pad + 1) }
    }
    fn kit_pad_color(&self, layer: u8, pad: usize, held: bool) -> crate::led_output::PadColor {
        use crate::led_output::PadColor;
        if layer == LAYER_PAD {
            return if held {
                PadColor::Green
            } else if pad == self.last_touched_pad {
                PadColor::Yellow
            } else if self.pad_resolves(pad) {
                PadColor::Blue
            } else {
                PadColor::Off
            };
        }
        self.step_pad_color(pad)
    }
}

impl App for SequencerApp {
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(
            self.controller_entries()
                .into_iter()
                .map(|(g, sel)| {
                    let group: String = self.group_name(g).to_string();
                    crate::app::Setting {
                        label: format!("{group} / {}", self.leaf_name(sel)),
                        value: self.leaf_value(sel),
                    }
                })
                .collect(),
        )
    }
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        if let Some((_, sel)) = self.controller_entries().get(index).copied() {
            self.edit(sel, delta);
        }
    }
    fn controller_select(&mut self, index: usize) {
        if let Some((group, sel)) = self.controller_entries().get(index).copied() {
            self.expanded[group] = true;

            self.list.selected = self
                .visible_rows()
                .iter()
                .position(|r| matches!(r,Row::Leaf(s) if *s==sel))
                .unwrap_or(self.list.selected);
        }
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.display_rows()
    }
    fn slint_selected(&self) -> usize {
        self.selected_row()
    }
    fn slint_windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        self.windowed_rows(visible)
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        crate::app::SlintExtra::Sequencer(self.step_grid_visual())
    }

    /// The transport -- global to the whole app, unlike Anemone/
    /// Madness's per-shape Running, so there's no "which one" to pick.
    fn running(&self) -> Option<bool> {
        Some(self.params.running.load(Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        let cur = self.params.running.load(Ordering::Relaxed);
        self.params.running.store(!cur, Ordering::Relaxed);
    }

    fn play_surface(&self) -> bool {
        true
    }

    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        crate::app::play_kit::settings_of(self)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        crate::app::play_kit::adjust_in(self, index, delta)
    }
    fn play_column(&self) -> Option<crate::app::PlayColumn> {
        (!self.kit.menu).then(|| self.kit.column(self))
    }

    /// F2 cycles STEP (step-sequencing, the default) -> PAD (Pad
    /// Perform, the same state `Selection::PadPerform` toggles from the
    /// menu) -> the kit's Controls and Moments -> back to STEP. One
    /// state, not a separate flag: `pad_perform` follows the layer.
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }

    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
        self.pad_perform = self.kit.layer_label() == PAD_LAYER;
    }

    /// Mirrors the pads on a physical controller. On STEP it's the
    /// currently-browsed track's step grid: green for a step that's
    /// programmed on ("activated" -- same steady color regardless of
    /// playhead position), red for the one step actually sounding right
    /// now (the playhead, but only while it's sitting on an active step
    /// *and* the transport is running -- a frozen "phantom" pad with no
    /// sound behind it would be misleading), off for everything else
    /// (see `step_pad_color`). PAD and the kit layers colour their own.
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.kit.led_overlay(self)
    }

    fn tick(&mut self, input: &Input) {
        // A menu edit of Pad Perform since last frame moves the pads.
        self.sync_pad_layer();
        // The play view takes the knobs and D-pad first; in the menu they
        // pass straight through. Pads reach the app only on STEP / PAD.
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        self.tick_app(&step.input);
        self.sync_pad_layer();
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(SequencerProcessor {
            params: Arc::clone(&self.params),
            step_timer: 0.0,
            voices: std::array::from_fn(|i| TrackVoice::new(i as u32)),
            mono_buf: Vec::new(),
            pending_fires: std::array::from_fn(|_| Vec::new()),
            pad_voices: std::array::from_fn(|_| SamplePlayer::default()),
            song_active: false,
            song_pos: 0,
            song_reps_done: 0,
            notes: std::mem::take(&mut self.track_outs),
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        self.draw_screen(fb);
    }
}

impl SequencerApp {
    /// The app's own per-frame handling, after the play kit has taken
    /// its share of the input (see `App::tick`).
    fn tick_app(&mut self, input: &Input) {
        if let Some(track) = self.grid_edit_track {
            self.tick_grid_edit(track, input);
            return;
        }
        if self.pad_perform {
            self.tick_pad_perform(input);
            return;
        }

        let rows = self.visible_rows();
        self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
        let current = rows.get(self.list.selected).copied();

        if input.knob1_press {
            if let Some(Row::Group(g)) = current {
                self.expanded[g] = true; // menus scroll, they don't collapse
            }
        }
        if let Some(Row::Leaf(sel)) = current {
            self.edit(sel, input.knob2);
            if input.knob2_press {
                self.reset(sel);
            }
        }

        self.last_track = self.current_track(&rows);
        let track = self.last_track;

        // Toggle on a fresh press (rising edge), not while held -- a
        // step is a pattern you set once, not a note you sustain.
        // Touching a pad also focuses it for Step Pitch, regardless of
        // whether this press turned it on or off.
        for i in 0..16 {
            if input.grid[i] && !self.prev_grid[i] {
                self.last_touched_step[track] = i;
                let cur = self.params.tracks[track].steps[i].load(Ordering::Relaxed);
                self.params.tracks[track].steps[i].store(!cur, Ordering::Relaxed);
            }
        }
        self.prev_grid = input.grid;
    }

    fn draw_screen(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(SEQUENCER_BG))
            .draw(fb)
            .ok();

        let title = MonoTextStyle::new(&SPLEEN_16X32, SEQUENCER_TITLE);
        Text::new("Sequencer", Point::new(16, 30), title).draw(fb).ok();

        let accent = MonoTextStyle::new(&SPLEEN_6X12, SEQUENCER_ACCENT);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, SEQUENCER_DIM);

        // --- Left: the dropdown menu (same shape as Plaits') ---
        let rows = self.visible_rows();
        let display_rows: Vec<(String, String)> = rows
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", self.group_name(*g)), self.group_summary(*g))
                }
                Row::Leaf(sel) => (format!("    {}", self.leaf_name(*sel)), self.leaf_value(*sel)),
            })
            .collect();
        if self.kit.menu {
            self.list.draw_themed(fb, 16, 44, 24, 10, &display_rows, SEQUENCER_BG, SEQUENCER_DIM, SEQUENCER_ACCENT);
        } else if let Some(col) = self.play_column() {
            // Stops short of the step grid's header at x=360.
            let pal = kit::draw::Palette { bg: SEQUENCER_BG, ink: SEQUENCER_TITLE, accent: SEQUENCER_ACCENT, dim: SEQUENCER_DIM, faint: SEQUENCER_STEP_OFF };
            kit::draw::column(fb, &col, 16, 40, 330, 285, pal);
        }

        // --- Right: the current track's 16 steps, as a 4x4 grid
        // matching the physical pad layout 1:1 (row-major, no flip --
        // unlike Plaits' pitch grid, step order has no "low/high"
        // sense that would call for one). ---
        let track = self.current_track(&rows);
        let rate_div = self.params.tracks[track].rate_div.load(Ordering::Relaxed).max(1);
        let rate_tag = if rate_div != 1 { format!(" ({rate_div}x rate)") } else { String::new() };
        let header = if self.grid_edit_track == Some(track) {
            format!("Track {} -- GRID EDIT: up/down pad, left/right note{rate_tag}", track + 1)
        } else {
            format!("Track {} -- grid edits this{rate_tag}", track + 1)
        };
        Text::new(&header, Point::new(360, 60), accent).draw(fb).ok();

        let grid_x = 370;
        let grid_y = 78;
        let cell_w = 60;
        let cell_h = 42;
        let gap = 8;
        // Polymeter: this track plays through only its own first
        // `length` steps -- the playhead is that track's own wrapped
        // position against the shared pulse, and steps past `length`
        // are dimmed to show they're programmed-but-not-played rather
        // than looking identical to ones that just haven't fired yet.
        let track_len = self.params.tracks[track].length.load(Ordering::Relaxed).clamp(1, NUM_STEPS);
        let playhead_step = (self.params.pulse.load(Ordering::Relaxed) / rate_div) % track_len;

        let focused_step = self.last_touched_step[track];
        for row in 0..4 {
            for col in 0..4 {
                let i = row * 4 + col;
                let active = self.params.tracks[track].steps[i].load(Ordering::Relaxed);
                let trimmed = i >= track_len;
                let is_playhead = i == playhead_step && !trimmed;
                let is_focused = i == focused_step;
                let x = grid_x + col as i32 * (cell_w + gap);
                let y = grid_y + row as i32 * (cell_h + gap);

                let fill = if trimmed {
                    SEQUENCER_STEP_TRIMMED
                } else if active {
                    SEQUENCER_STEP_ACTIVE
                } else {
                    SEQUENCER_STEP_OFF
                };
                Rectangle::new(Point::new(x, y), Size::new(cell_w as u32, cell_h as u32))
                    .into_styled(PrimitiveStyle::with_fill(fill))
                    .draw(fb)
                    .ok();

                // Playhead takes priority (brighter/thicker); a
                // focused-but-not-playing step still gets a dim
                // outline so it's clear which step Step Pitch edits
                // -- kept as a cool blue, deliberately outside this
                // app's own red family, so it reads as a distinct
                // "this one's different" marker rather than more red.
                let (border_color, border_weight) = if is_playhead {
                    (SEQUENCER_ACCENT, 2)
                } else if is_focused {
                    (Rgb565::new(20, 40, 63), 2)
                } else {
                    (SEQUENCER_BORDER_DIM, 1)
                };
                Rectangle::new(Point::new(x, y), Size::new(cell_w as u32, cell_h as u32))
                    .into_styled(PrimitiveStyle::with_stroke(border_color, border_weight))
                    .draw(fb)
                    .ok();

                let trimmed_style = MonoTextStyle::new(&SPLEEN_6X12, SEQUENCER_LABEL_TRIMMED);
                let label_style = if trimmed { trimmed_style } else if active || is_playhead { accent } else { dim };
                let step_pitch = self.params.tracks[track].step_pitch[i].load(Ordering::Relaxed);
                let rolls = self.params.tracks[track].step_rolls[i].load(Ordering::Relaxed);
                let mut label = format!("{}", i + 1);
                if step_pitch != 0 {
                    label.push_str(&format!(" {:+}", step_pitch));
                }
                if rolls > 1 {
                    label.push_str(&format!(" x{rolls}"));
                }
                let tr = &self.params.tracks[track];
                if tr.step_accent[i].load(Ordering::Relaxed) {
                    label.push('!');
                }
                if tr.step_flam[i].get() > 0.0 {
                    label.push_str(" fl");
                }
                let vel = tr.step_vel[i].get();
                if vel < 0.995 {
                    label.push_str(&format!(" v{:.0}", vel * 100.0));
                }
                let prob = tr.step_prob[i].get();
                if prob < 0.995 {
                    label.push_str(&format!(" {:.0}%", prob * 100.0));
                }
                Text::new(&label, Point::new(x + 6, y + cell_h - 8), label_style).draw(fb).ok();
            }
        }

        let hint = if !self.kit.menu {
            // Grid Edit's knob moves live in the menu; on the play view
            // its pads still jump+preview, so say where the rest went.
            let pads = if self.grid_edit_track.is_some() { "pads: grid edit (R1 to exit)" } else { "F2: pads" };
            format!("L/R: dial (SELECT: next)   U/D: track   {pads}   F3: play/stop   R1: menu")
        } else if self.grid_edit_track == Some(track) {
            format!(
                "knob1: scroll pad (Step {})   knob2: set note   pad: jump+preview   press knob1: exit",
                self.last_touched_step[track] + 1
            )
        } else {
            match rows.get(self.list.selected) {
                Some(Row::Group(_)) => "up/down: browse   SELECT: expand/collapse".to_string(),
                Some(Row::Leaf(sel)) => format!("left/right: change {}   hold SELECT: reset", self.leaf_name(*sel)),
                None => String::new(),
            }
        };
        Text::new(&hint, Point::new(16, 337), dim).draw(fb).ok();
    }
}

/// A small built-in synth voice covering Kick/Snare/Hat/Clap -- not
/// Plaits' 3-layer engines, just enough to be a usable drum kit without
/// samples.
struct DrumVoice {
    phase: f32,
    env: f32,
    pitch_env: f32,
    lp: f32, // lowpass state, reused as the basis for Hat's crude highpass
    rng: u32,
    /// The 808/909 voices (kinds past the basic four).
    machine: drums::Voice,
}

impl DrumVoice {
    fn new(seed: u32) -> Self {
        Self { phase: 0.0, env: 0.0, pitch_env: 0.0, lp: 0.0, rng: 0x9E3779B9 ^ (seed.wrapping_mul(0x85EBCA6B) | 1), machine: drums::Voice::new(seed) }
    }

    fn next_rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn trigger(&mut self) {
        self.env = 1.0;
        self.pitch_env = 1.0;
        self.phase = 0.0;
        self.machine.trigger();
    }

    fn render(&mut self, kind: u32, decay: f32, pitch_semitones: i32, sample_rate: f32) -> f32 {
        if kind as usize >= BASIC_DRUM_KINDS {
            return self.machine.render(drums::Kind::from_index(kind as usize - BASIC_DRUM_KINDS), decay, pitch_semitones, sample_rate);
        }
        let pitch_mult = 2f32.powf(pitch_semitones as f32 / 12.0);
        match kind {
            0 => {
                // Kick: sine with a fast downward pitch sweep on top of
                // the amplitude decay.
                let freq = 55.0 * pitch_mult * (1.0 + self.pitch_env * 2.5);
                self.phase = (self.phase + freq / sample_rate).fract();
                self.pitch_env *= (-1.0 / (sample_rate * 0.05)).exp();
                let coef = (-1.0 / (sample_rate * (0.05 + decay * 0.6))).exp();
                let out = (self.phase * std::f32::consts::TAU).sin() * self.env;
                self.env *= coef;
                out
            }
            1 => {
                // Snare: a decaying tone blended with noise.
                let tone_freq = 180.0 * pitch_mult;
                self.phase = (self.phase + tone_freq / sample_rate).fract();
                let noise = self.next_rand();
                let coef = (-1.0 / (sample_rate * (0.03 + decay * 0.4))).exp();
                let out = ((self.phase * std::f32::consts::TAU).sin() * 0.4 + noise * 0.6) * self.env;
                self.env *= coef;
                out
            }
            2 => {
                // Hat: crude highpass (noise minus its own lowpassed
                // copy), short decay.
                let noise = self.next_rand();
                self.lp += (noise - self.lp) * 0.5;
                let hp = noise - self.lp;
                let coef = (-1.0 / (sample_rate * (0.01 + decay * 0.15))).exp();
                let out = hp * self.env;
                self.env *= coef;
                out
            }
            _ => {
                // Clap: a noise burst, decay tuned a bit longer/looser
                // than the hat for a "splashy" feel.
                let noise = self.next_rand();
                let coef = (-1.0 / (sample_rate * (0.04 + decay * 0.3))).exp();
                let out = noise * self.env;
                self.env *= coef;
                out
            }
        }
    }
}

/// One-shot playback with the same linear-interpolation resampling
/// PlaitsVoice's own resampler uses, so a sample's native rate doesn't
/// have to match the device's.
struct SamplePlayer {
    pos: f32,
    /// The sample-frame position playback stops at -- `f32::MAX` (the
    /// default, via `trigger`) means "play to the buffer's natural
    /// end," same as before chopping existed. `trigger_chop` sets a
    /// real stop point instead, for a pad "chopped" to a slice of a
    /// longer sample -- see `Params::pad_start`/`pad_end`.
    end_pos: f32,
    playing: bool,
}

impl Default for SamplePlayer {
    fn default() -> Self {
        Self { pos: 0.0, end_pos: f32::MAX, playing: false }
    }
}

impl SamplePlayer {
    fn trigger(&mut self) {
        self.pos = 0.0;
        self.end_pos = f32::MAX;
        self.playing = true;
    }

    /// Starts playback at `start_frac` of `len` sample-frames and
    /// stops at `end_frac` -- both 0..1, `end_frac` clamped to always
    /// be at least one frame past `start_frac` so a chop with
    /// `end <= start` still plays a single frame rather than silently
    /// doing nothing.
    fn trigger_chop(&mut self, start_frac: f32, end_frac: f32, len: usize) {
        let len_f = (len.max(1) - 1) as f32;
        self.pos = (start_frac.clamp(0.0, 1.0) * len_f).min(len_f);
        self.end_pos = ((end_frac.clamp(0.0, 1.0) * len_f).max(self.pos + 1.0)).min(len_f + 1.0);
        self.playing = true;
    }

    fn render(&mut self, data: &[f32], native_rate: f32, device_rate: f32, pitch_semitones: i32) -> f32 {
        if !self.playing || data.len() < 2 {
            return 0.0;
        }
        let ratio = (native_rate / device_rate) * 2f32.powf(pitch_semitones as f32 / 12.0);
        let i = self.pos as usize;
        if i + 1 >= data.len() || self.pos >= self.end_pos {
            self.playing = false;
            return 0.0;
        }
        let frac = self.pos - i as f32;
        let sample = data[i] + (data[i + 1] - data[i]) * frac;
        self.pos += ratio.max(0.01);
        sample
    }
}

struct TrackVoice {
    drum: DrumVoice,
    plaits: PlaitsVoice,
    sample: SamplePlayer,
    /// Reused block-to-block for Plaits' batch-oriented `render` --
    /// same allocation-free pattern PlaitsProcessor uses for its own
    /// mix buffers.
    plaits_buf: Vec<f32>,
    /// Separate from DrumVoice's own internal noise RNG -- this one's
    /// rolled once per step to decide whether an active step actually
    /// sounds (see `probability`), so it shouldn't perturb (or be
    /// perturbed by) the drum synthesis noise sequence.
    rng: u32,
    /// The track's Pitch plus that step's own Step Pitch, latched at
    /// the moment a step actually triggers and held until the next
    /// one -- not read live every block, so a later step's Step Pitch
    /// can't bend a still-decaying earlier hit's tail.
    current_pitch: i32,
    /// Per-hit gain multiplier -- 1.0 normally, or Humanize's random
    /// velocity jitter for that particular hit, latched at trigger
    /// time same as `current_pitch`.
    current_gain: f32,
}

impl TrackVoice {
    fn new(seed: u32) -> Self {
        Self {
            drum: DrumVoice::new(seed),
            plaits: PlaitsVoice::new(),
            sample: SamplePlayer::default(),
            plaits_buf: Vec::new(),
            rng: 0x2545F491 ^ (seed.wrapping_mul(0xBF58476D) | 1),
            current_pitch: 0,
            current_gain: 1.0,
        }
    }

    fn next_rand01(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f32 / u32::MAX as f32
    }
}

struct SequencerProcessor {
    params: Arc<Params>,
    step_timer: f32,
    voices: [TrackVoice; NUM_TRACKS],
    mono_buf: Vec<f32>,
    /// Per-track queue of not-yet-fired hits: (seconds remaining,
    /// gain for that hit). Every trigger -- the step's own on-beat
    /// hit and every Roll repeat -- goes through here, even ones
    /// scheduled for "right now" (0 seconds), so Rolls/Step
    /// Delay/Humanize are just different ways of populating the same
    /// queue rather than three separate mechanisms. Firing still only
    /// happens once per block (see `process`), so multiple entries
    /// landing inside one block will collapse to whichever fires
    /// last -- a real but minor precision limit at high BPM/roll
    /// counts, shared with Plaits' existing block-batched triggering.
    pending_fires: [Vec<(f32, f32)>; NUM_TRACKS],
    pad_voices: [SamplePlayer; NUM_PADS],
    /// Song mode's own audio-thread-only playback state -- not shared
    /// with `Params` except through `song_pos`'s one-way status write
    /// and the `switch_pattern` calls this drives (see `process`'s
    /// bar-boundary logic). `song_active` tracks whether `Params::
    /// song_mode` was on as of the *previous* block, so turning it on
    /// this block is detected as a fresh transition (reset song_pos to
    /// slot 0) rather than resuming wherever this state happened to be
    /// left from the last time it was on.
    song_active: bool,
    song_pos: usize,
    /// How many full bars of the current song slot's pattern have
    /// played so far -- compared against that slot's own Repeats to
    /// decide when to advance.
    song_reps_done: usize,
    /// "Other app" tracks' note outputs.
    notes: Vec<NoteOut>,
}

impl AudioProcessor for SequencerProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let frames = buffer.len() / channels;
        self.mono_buf.clear();
        self.mono_buf.resize(frames, 0.0);

        let bpm = self.params.bpm.get().max(1.0);
        let steps_per_beat = SUBDIVISIONS[self.params.subdivision.load(Ordering::Relaxed) % SUBDIVISIONS.len()].1;
        let base_step = (60.0 / bpm / steps_per_beat).max(0.001);
        let swing = self.params.swing.get().clamp(0.0, MAX_SWING);
        let dt = frames as f32 / sample_rate;

        // Plaits triggers are block-batched (see TrackVoice::plaits_buf),
        // so a mid-block step just marks "fire on this block's render
        // call" rather than triggering immediately like Drum/Sample do.
        let mut plaits_trigger = [false; NUM_TRACKS];

        // Grid Edit's audition request (see Params::audition_pending):
        // an unconditional, un-gated fire straight into the same
        // pending-fires queue every normal step hit goes through, so
        // it's picked up by the exact same instrument-dispatch code
        // below rather than needing its own copy of it.
        for t in 0..NUM_TRACKS {
            if self.params.audition_pending[t].swap(false, Ordering::Relaxed) {
                let step = self.params.audition_step[t].load(Ordering::Relaxed).min(NUM_STEPS - 1);
                let base_pitch = self.params.tracks[t].pitch.load(Ordering::Relaxed);
                let step_pitch = self.params.tracks[t].step_pitch[step].load(Ordering::Relaxed);
                self.voices[t].current_pitch = base_pitch + step_pitch;
                self.pending_fires[t].push((0.0, 1.0));
            }
        }

        // Stopped: the clock simply doesn't advance at all -- not
        // reset to step 0, not left to "catch up" in one burst on
        // resume, just paused exactly where it was (skipping the
        // whole block below, not just the decrement, matters here: a
        // `step_timer` that was already <= 0 the instant Stop was
        // pressed must not still fire that pending step). Whatever's
        // already in `pending_fires` (and the per-track render loop
        // below) still runs either way, so anything already
        // triggered keeps decaying naturally instead of being cut off.
        // Song mode just switched on (this block, or since the last
        // one processed) -- jump straight to slot 0 instead of
        // waiting for the next bar boundary below, so turning it on
        // always starts the arrangement from the top.
        let song_mode = self.params.song_mode.load(Ordering::Relaxed);
        if song_mode && !self.song_active {
            self.song_pos = 0;
            self.song_reps_done = 0;
            let target = self.params.song_slot_pattern[0].load(Ordering::Relaxed);
            switch_pattern(&self.params, target);
            self.params.song_pos.store(0, Ordering::Relaxed);
        }
        self.song_active = song_mode;

        if self.params.running.load(Ordering::Relaxed) {
            self.step_timer -= dt;
        }
        while self.params.running.load(Ordering::Relaxed) && self.step_timer <= 0.0 {
            let next = self.params.pulse.load(Ordering::Relaxed).wrapping_add(1);
            self.params.pulse.store(next, Ordering::Relaxed);
            // Swing keyed off the shared pulse itself, not each
            // track's own wrapped step -- it's a feel applied to the
            // clock, the same for every track regardless of that
            // track's Length.
            let swung = if next % 2 == 1 { base_step * (1.0 + swing) } else { base_step * (1.0 - swing) };
            self.step_timer += swung.max(0.001);

            // Song mode's automatic pattern advance, keyed to every
            // 16-step bar of the *shared* pulse regardless of any
            // individual track's own (shorter, polymeter) Length --
            // patterns still change on a clean, predictable bar
            // boundary rather than at a different moment for every
            // possible track-length combination.
            if song_mode && next.is_multiple_of(NUM_STEPS) {
                self.song_reps_done += 1;
                let target_reps = self.params.song_slot_repeats[self.song_pos].load(Ordering::Relaxed).max(1);
                if self.song_reps_done >= target_reps {
                    self.song_reps_done = 0;
                    let song_len = self.params.song_length.load(Ordering::Relaxed).clamp(1, NUM_SONG_SLOTS);
                    self.song_pos = (self.song_pos + 1) % song_len;
                    let target = self.params.song_slot_pattern[self.song_pos].load(Ordering::Relaxed);
                    switch_pattern(&self.params, target);
                    self.params.song_pos.store(self.song_pos, Ordering::Relaxed);
                }
            }

            for t in 0..NUM_TRACKS {
                // Track Rate: this track only advances (and
                // evaluates) a step once every `rate_div` pulses --
                // every other pulse it's still mid-way through
                // holding its current step, so there's nothing new to
                // trigger. `1` (default) passes every pulse, exactly
                // as before this existed. See `TrackParams::rate_div`.
                let rate_div = self.params.tracks[t].rate_div.load(Ordering::Relaxed).max(1);
                if !next.is_multiple_of(rate_div) {
                    continue;
                }
                // Polymeter: this track plays through only its own
                // first `length` steps before wrapping, against the
                // *same* shared `next` every other track also
                // advances by -- see `TrackParams::length`.
                let track_len = self.params.tracks[t].length.load(Ordering::Relaxed).clamp(1, NUM_STEPS);
                let step = (next / rate_div) % track_len;
                if !self.params.tracks[t].steps[step].load(Ordering::Relaxed) {
                    continue;
                }
                // Rolled once per active step -- at 100% (the
                // default) this always passes, so existing patterns
                // play exactly as before. Probability gates the whole
                // step (including every Roll repeat), not each hit
                // independently -- a ratchet shouldn't get random
                // silent gaps in the middle of it.
                let probability = self.params.tracks[t].probability.get() * self.params.tracks[t].step_prob[step].get();
                if self.voices[t].next_rand01() >= probability {
                    continue;
                }
                let base_pitch = self.params.tracks[t].pitch.load(Ordering::Relaxed);
                let step_pitch = self.params.tracks[t].step_pitch[step].load(Ordering::Relaxed);
                self.voices[t].current_pitch = base_pitch + step_pitch;

                // Schedule every hit -- the on-beat one and any Roll
                // repeats -- as (time remaining, gain) entries, rather
                // than firing directly. A plain, untouched step
                // (delay 0, 1 roll, no humanize) schedules one entry
                // at 0.0, which fires within this very block below,
                // matching the old immediate-fire behavior exactly.
                let delay_frac = self.params.tracks[t].step_delay[step].get().clamp(0.0, MAX_STEP_DELAY_FRAC);
                let rolls = self.params.tracks[t].step_rolls[step].load(Ordering::Relaxed).clamp(MIN_ROLLS, MAX_ROLLS);
                let humanize = self.params.humanize.get().clamp(0.0, 1.0);
                // How hard this step hits: its own velocity, boosted when it is
                // accented. Folded into every hit's gain below.
                let accent = if self.params.tracks[t].step_accent[step].load(Ordering::Relaxed) { 1.0 + self.params.tracks[t].accent.get() } else { 1.0 };
                let step_gain = self.params.tracks[t].step_vel[step].get().clamp(MIN_STEP_VELOCITY, 1.0) * accent;
                let flam = self.params.tracks[t].step_flam[step].get().clamp(0.0, 1.0);
                // Rolls/Delay/Humanize's timing are all fractions of
                // this step's own *real* duration -- `swung` is just
                // one pulse's worth, so a Rate > 1x track (whose step
                // spans several pulses) scales it up first, or a
                // roll/delay/jitter would only ever land within the
                // first pulse of a much longer held note.
                let step_duration = swung * rate_div as f32;
                let roll_interval = step_duration / rolls as f32;
                for r in 0..rolls {
                    let base_offset = delay_frac * step_duration + roll_interval * r as f32;
                    let time_jitter = if humanize > 0.0 {
                        (self.voices[t].next_rand01() * 2.0 - 1.0) * MAX_HUMANIZE_TIME_FRAC * humanize * step_duration
                    } else {
                        0.0
                    };
                    // A negative jitter that would require firing in
                    // the past just fires immediately instead -- this
                    // sim has no look-ahead scheduling to actually
                    // move a hit earlier than "now".
                    let time_remaining = (base_offset + time_jitter).max(0.0);
                    let gain = if humanize > 0.0 {
                        (1.0 + (self.voices[t].next_rand01() * 2.0 - 1.0) * MAX_HUMANIZE_VELOCITY_FRAC * humanize).clamp(0.0, 1.5)
                    } else {
                        1.0
                    };
                    let gain = gain * step_gain;
                    if r == 0 && flam > 0.0 {
                        // A flam: a soft grace note on the beat, then the main
                        // hit a few ms later (there is no look-ahead, so the
                        // main hit moves later rather than the grace earlier).
                        let gap = MIN_FLAM_S + flam * (MAX_FLAM_S - MIN_FLAM_S);
                        self.pending_fires[t].push((time_remaining, gain * FLAM_GRACE_GAIN));
                        self.pending_fires[t].push((time_remaining + gap, gain));
                    } else {
                        self.pending_fires[t].push((time_remaining, gain));
                    }
                }
            }
        }

        // Fire whatever's due. Same block-level granularity as the
        // old immediate trigger (DrumVoice/SamplePlayer start their
        // envelope at the top of whatever block `render` is next
        // called for, regardless of the exact sample offset within
        // it), so an untouched step's single 0.0-second entry above
        // fires here exactly as it used to fire inline.
        for t in 0..NUM_TRACKS {
            let mut i = 0;
            while i < self.pending_fires[t].len() {
                self.pending_fires[t][i].0 -= dt;
                if self.pending_fires[t][i].0 <= 0.0 {
                    self.voices[t].current_gain = self.pending_fires[t][i].1;
                    match self.params.tracks[t].instrument.load(Ordering::Relaxed) {
                        INSTRUMENT_EXTERNAL => {
                            if let Some(out) = self.notes.get_mut(t) {
                                let note = (60 + self.voices[t].current_pitch).clamp(0, 127) as u8;
                                let vel = (self.voices[t].current_gain * 100.0).clamp(1.0, 127.0) as u8;
                                let gate = (0.03 + self.params.tracks[t].decay.get() * 0.97) * sample_rate;
                                out.trigger(note, vel, gate as u32);
                            }
                        }
                        1 => plaits_trigger[t] = true,
                        2 => self.voices[t].sample.trigger(),
                        _ => {
                            let kind = self.params.tracks[t].drum_kind.load(Ordering::Relaxed) as usize;
                            // A closed hat cuts off any open hat ringing on another track.
                            if kind >= BASIC_DRUM_KINDS && drums::Kind::from_index(kind - BASIC_DRUM_KINDS).is_closed_hat() {
                                for o in 0..NUM_TRACKS {
                                    let other = self.params.tracks[o].drum_kind.load(Ordering::Relaxed) as usize;
                                    if o != t
                                        && self.params.tracks[o].instrument.load(Ordering::Relaxed) == 0
                                        && other >= BASIC_DRUM_KINDS
                                        && drums::Kind::from_index(other - BASIC_DRUM_KINDS).is_open_hat()
                                    {
                                        self.voices[o].drum.machine.choke();
                                    }
                                }
                            }
                            self.voices[t].drum.trigger()
                        }
                    }
                    self.pending_fires[t].remove(i);
                } else {
                    i += 1;
                }
            }
        }

        for out in self.notes.iter_mut() {
            out.advance(frames as u32);
        }

        // If any track is soloed, only soloed tracks reach the
        // output -- Mute is ignored while that's true, same as most
        // DAWs/grooveboxes (soloing is a deliberate "just this one"
        // override, not something a track's own Mute should be able
        // to fight).
        let any_solo = (0..NUM_TRACKS).any(|t| self.params.tracks[t].solo.load(Ordering::Relaxed));
        for t in 0..NUM_TRACKS {
            let audible = if any_solo { self.params.tracks[t].solo.load(Ordering::Relaxed) } else { !self.params.tracks[t].mute.load(Ordering::Relaxed) };
            if !audible {
                continue;
            }
            let volume =
                (self.params.tracks[t].volume.get() + self.params.tracks[t].ext_volume.get()).clamp(0.0, 1.0) * self.voices[t].current_gain;
            let pitch = self.voices[t].current_pitch;
            let decay = self.params.tracks[t].decay.get();

            match self.params.tracks[t].instrument.load(Ordering::Relaxed) {
                1 => {
                    let engine = self.params.tracks[t].plaits_engine.load(Ordering::Relaxed) as i32;
                    let params = PlaitsParams {
                        engine,
                        note: 60.0 + pitch as f32,
                        harmonics: self.params.tracks[t].plaits_harmonics.get(),
                        timbre: self.params.tracks[t].plaits_timbre.get(),
                        morph: 0.5,
                        decay,
                        lpg_colour: 0.5,
                        trigger: plaits_trigger[t],
                    };
                    let voice = &mut self.voices[t];
                    voice.plaits_buf.clear();
                    voice.plaits_buf.resize(frames, 0.0);
                    voice.plaits.render(&mut voice.plaits_buf, sample_rate, &params);
                    for (m, s) in self.mono_buf.iter_mut().zip(voice.plaits_buf.iter()) {
                        *m += *s * volume;
                    }
                }
                2 => {
                    let pack_idx = self.params.tracks[t].sample_pack.load(Ordering::Relaxed);
                    let type_idx = self.params.tracks[t].sample_type.load(Ordering::Relaxed);
                    let file_idx = self.params.tracks[t].sample_file.load(Ordering::Relaxed);
                    let slot = resolve_sample(&self.params.sample_packs, pack_idx, type_idx, file_idx)
                        .and_then(|i| self.params.samples.get(i));
                    if let Some(slot) = slot {
                        // Decodes on this track's first-ever trigger
                        // of this particular sample, then reuses the
                        // cached result forever after -- see
                        // `SampleSlot::decoded`.
                        let (data, rate) = slot.decoded();
                        let voice = &mut self.voices[t];
                        for m in self.mono_buf.iter_mut() {
                            *m += voice.sample.render(data, rate, sample_rate, pitch) * volume;
                        }
                    }
                }
                _ => {
                    let kind = self.params.tracks[t].drum_kind.load(Ordering::Relaxed);
                    let voice = &mut self.voices[t];
                    for m in self.mono_buf.iter_mut() {
                        *m += voice.drum.render(kind, decay, pitch, sample_rate) * volume;
                    }
                }
            }
        }

        // The pad performance bank -- independent of the step
        // sequencer's transport (pads trigger live regardless of
        // `running`), each choking itself on retrigger (`trigger_chop`
        // just restarts the same voice, same as every one-shot in
        // this app).
        for p in 0..NUM_PADS {
            if !self.params.pad_pending[p].swap(false, Ordering::Relaxed) {
                continue;
            }
            let sample_idx = self.params.pad_sample[p].load(Ordering::Relaxed);
            if let Some(slot) = self.params.samples.get(sample_idx) {
                let (data, _) = slot.decoded();
                let start = self.params.pad_start[p].get();
                let end = self.params.pad_end[p].get();
                self.pad_voices[p].trigger_chop(start, end, data.len());
            }
        }
        for p in 0..NUM_PADS {
            if !self.pad_voices[p].playing {
                continue;
            }
            let sample_idx = self.params.pad_sample[p].load(Ordering::Relaxed);
            let Some(slot) = self.params.samples.get(sample_idx) else {
                continue;
            };
            let (data, rate) = slot.decoded();
            let volume = self.params.pad_volume[p].get();
            for m in self.mono_buf.iter_mut() {
                *m += self.pad_voices[p].render(data, rate, sample_rate, 0) * volume;
            }
        }

        {
            let mut bus_out = self.params.bus_out.lock().unwrap();
            bus_out.clear();
            bus_out.extend_from_slice(&self.mono_buf);
        }

        // The Mixer app's channel fader for this app -- applied only
        // to what reaches the device, not to `bus_out` above (see
        // plaits.rs for the same pattern).
        let mix_level = (self.params.mix_level.get() + self.params.ext_mix_level.get()).clamp(0.0, 2.0);
        for (frame, sample) in buffer.chunks_mut(channels).zip(self.mono_buf.iter()) {
            for out in frame.iter_mut() {
                *out = *sample * 0.6 * mix_level; // headroom -- up to 4 tracks summed
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a trivially small, valid mono WAV file -- just enough
    /// for `decode_wav` to succeed; content doesn't matter for these
    /// tree-shape tests.
    fn write_test_wav(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: 44100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        writer.write_sample(0i16).unwrap();
        writer.finalize().unwrap();
    }

    /// A scratch directory under the OS temp dir, deleted on drop so
    /// a panicking assertion doesn't leave litter behind.
    struct ScratchDir(std::path::PathBuf);
    impl ScratchDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("portamax_seq_test_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The `samples/<pack>/<type>/<file>.wav` layout, plus loose files
    /// at both the root and pack levels, must all resolve into the
    /// expected pack/type tree with consistent flat indices.
    #[test]
    fn load_samples_builds_expected_pack_tree() {
        let scratch = ScratchDir::new("pack_tree");
        let root = &scratch.0;
        write_test_wav(&root.join("loose_root.wav"));
        write_test_wav(&root.join("PackA/Kick/k1.wav"));
        write_test_wav(&root.join("PackA/Kick/k2.wav"));
        write_test_wav(&root.join("PackA/Snare/s1.wav"));
        write_test_wav(&root.join("PackB/loose_in_pack.wav"));

        let (slots, packs) = load_samples(root);

        let pack_names: Vec<&str> = packs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(pack_names, vec!["(root)", "PackA", "PackB"], "unexpected pack ordering/names: {pack_names:?}");

        let root_pack = &packs[0];
        assert_eq!(root_pack.types.len(), 1);
        assert_eq!(root_pack.types[0].name, "(loose)");
        assert_eq!(root_pack.types[0].sample_indices.len(), 1);

        let pack_a = &packs[1];
        let type_names: Vec<&str> = pack_a.types.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(type_names, vec!["Kick", "Snare"], "unexpected type ordering/names: {type_names:?}");
        assert_eq!(pack_a.types[0].sample_indices.len(), 2, "Kick should have 2 files");
        assert_eq!(pack_a.types[1].sample_indices.len(), 1, "Snare should have 1 file");

        let pack_b = &packs[2];
        assert_eq!(pack_b.types.len(), 1);
        assert_eq!(pack_b.types[0].name, "(loose)", "a file loose in a pack folder (no type subfolder) should land here");

        // Every recorded index must actually resolve to a real slot.
        for pack in &packs {
            for ty in &pack.types {
                for &idx in &ty.sample_indices {
                    assert!(slots.get(idx).is_some(), "index {idx} in {}/{} out of range", pack.name, ty.name);
                }
            }
        }
        assert_eq!(slots.len(), 5, "expected all 5 wav files to be scanned");
    }

    /// Scanning must not decode anything -- that's the whole point of
    /// deferring it (see `SampleSlot`'s doc comment). Decoding must
    /// only happen the first time `decoded()` is actually called, and
    /// the result must then be cached rather than re-decoded.
    #[test]
    fn scanning_does_not_decode_and_decoding_is_cached() {
        let scratch = ScratchDir::new("lazy_decode");
        let root = &scratch.0;
        write_test_wav(&root.join("one.wav"));

        let (slots, _packs) = load_samples(root);
        assert_eq!(slots.len(), 1);
        assert!(slots[0].decoded.get().is_none(), "scanning must not have decoded the file yet");

        let (data_a, rate_a) = slots[0].decoded();
        assert!(slots[0].decoded.get().is_some(), "decoded() must cache its result");
        let (data_b, rate_b) = slots[0].decoded();
        assert_eq!(data_a, data_b, "a second call must return the same cached data, not re-decode");
        assert_eq!(rate_a, rate_b);
    }

    /// `resolve_sample` must map a (pack, type, file) selection to the
    /// right flat slot, and fail closed (None) for anything out of
    /// range rather than panicking -- important since these indices
    /// are plain user-adjustable knob values.
    #[test]
    fn resolve_sample_maps_selection_and_rejects_out_of_range() {
        let scratch = ScratchDir::new("resolve");
        let root = &scratch.0;
        write_test_wav(&root.join("PackA/Kick/k1.wav"));
        write_test_wav(&root.join("PackA/Kick/k2.wav"));
        let (_slots, packs) = load_samples(root);

        assert_eq!(resolve_sample(&packs, 0, 0, 0), Some(0));
        assert_eq!(resolve_sample(&packs, 0, 0, 1), Some(1));
        assert_eq!(resolve_sample(&packs, 0, 0, 2), None, "file position past the end");
        assert_eq!(resolve_sample(&packs, 0, 1, 0), None, "type index past the end");
        assert_eq!(resolve_sample(&packs, 1, 0, 0), None, "pack index past the end");
    }

    fn new_processor() -> (Arc<Params>, SequencerProcessor) {
        let modbus = ModBus::new();
        let audio_bus = AudioBus::new();
        let mixer_bus = MixerBus::new();
        let params = Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus));
        // Test-only convenience: the *production* default is stopped
        // (see Params::new's doc comment / the "every app starts
        // stopped" mandate), but almost every test built on this
        // helper exists specifically to exercise playback/trigger
        // behavior, so starting the transport running here saves
        // every one of them repeating the same line. Tests that
        // specifically care about the stopped state (e.g.
        // `stopped_transport_freezes_step_clock`) explicitly store
        // `false` themselves regardless.
        params.running.store(true, Ordering::Relaxed);
        let proc = SequencerProcessor {
            params: Arc::clone(&params),
            step_timer: 0.0,
            voices: std::array::from_fn(|i| TrackVoice::new(i as u32)),
            mono_buf: Vec::new(),
            pending_fires: std::array::from_fn(|_| Vec::new()),
            pad_voices: std::array::from_fn(|_| SamplePlayer::default()),
            song_active: false,
            song_pos: 0,
            song_reps_done: 0,
            notes: Vec::new(),
        };
        (params, proc)
    }

    /// Rolls must schedule more than one pending hit for a step, not
    /// just fire once -- the "only one note triggers" shape of bug,
    /// this time for ratchets within a single step.
    /// Runs two bars of a one-step pattern and returns the track's loudest sample.
    fn peak_with(setup: impl Fn(&Params)) -> f32 {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);
        setup(&params);
        let mut buffer = vec![0.0f32; 512 * 2];
        let mut peak = 0.0f32;
        for _ in 0..200 {
            proc.process(&mut buffer, 2, 48000.0);
            peak = buffer.iter().fold(peak, |m, v| m.max(v.abs()));
        }
        peak
    }

    #[test]
    fn step_velocity_and_accent_set_how_hard_a_step_hits() {
        let full = peak_with(|_| {});
        let soft = peak_with(|p| p.tracks[0].step_vel[1].set(0.3));
        assert!(full > 0.01, "the drum sounds at all: {full}");
        assert!((soft / full - 0.3).abs() < 0.05, "30% velocity is 30% as loud: {soft} vs {full}");
        let accented = peak_with(|p| p.tracks[0].step_accent[1].store(true, Ordering::Relaxed));
        assert!((accented / full - 1.0 - DEFAULT_ACCENT).abs() < 0.05, "an accent adds the track's amount: {accented} vs {full}");
        let strong = peak_with(|p| {
            p.tracks[0].step_accent[1].store(true, Ordering::Relaxed);
            p.tracks[0].accent.set(1.0);
        });
        assert!(strong > accented, "more accent amount, louder");
    }

    #[test]
    fn step_chance_gates_a_step() {
        assert_eq!(peak_with(|p| p.tracks[0].step_prob[1].set(0.0)), 0.0, "0% never plays");
        assert!(peak_with(|p| p.tracks[0].step_prob[1].set(1.0)) > 0.01, "100% always plays");
        // Half the time: over many bars some hits land and some don't, so the
        // result is audible, and track probability multiplies with it.
        assert_eq!(peak_with(|p| { p.tracks[0].step_prob[1].set(1.0); p.tracks[0].probability.set(0.0); }), 0.0);
    }

    #[test]
    fn a_flam_adds_a_grace_note_before_the_main_hit() {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);
        params.tracks[0].step_flam[1].set(1.0);
        let mut buffer = vec![0.0f32; 512 * 2];
        let mut most_pending = 0;
        for _ in 0..200 {
            proc.process(&mut buffer, 2, 48000.0);
            most_pending = most_pending.max(proc.pending_fires[0].len());
        }
        assert!(most_pending >= 1, "the main hit waits out the flam gap");
        // The flam leaves the pattern's other parameters alone and survives a pattern switch.
        let snap = PatternSnapshot::capture(&params.tracks[0]);
        assert_eq!(snap.step_flam[1], 1.0);
        assert!(!snap.step_accent[1] && snap.step_vel[1] == 1.0 && snap.step_prob[1] == 1.0);
    }

    #[test]
    fn rolls_schedule_multiple_hits() {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);
        params.tracks[0].step_rolls[1].store(3, Ordering::Relaxed);

        let mut buffer = vec![0.0f32; 512 * 2];
        let mut saw_multiple_pending = false;
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
            if proc.pending_fires[0].len() >= 2 {
                saw_multiple_pending = true;
            }
        }
        assert!(saw_multiple_pending, "3 rolls should leave more than one hit still pending right after the step fires");
    }

    /// A step with no Roll, Step Delay, or Humanize set must still
    /// fire in the very same block it's due -- Rolls/Step Delay/
    /// Humanize sharing one scheduling queue must not add latency to
    /// an untouched pattern.
    #[test]
    fn untouched_step_still_fires_immediately() {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);

        let mut buffer = vec![0.0f32; 512 * 2];
        let mut fired_block = None;
        for block in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
            if proc.voices[0].drum.env > 0.0 && fired_block.is_none() {
                fired_block = Some(block);
            }
        }
        // Step 1 (index 1) at the default 1/16 subdivision and 120 BPM
        // is due after one 0.125s step -- well within a couple of
        // 512-sample (10.7ms) blocks -- and must never sit pending.
        assert!(matches!(fired_block, Some(b) if b <= 2), "expected an immediate fire within ~2 blocks, got {fired_block:?}");
        assert!(proc.pending_fires[0].is_empty(), "an untouched step must not leave anything queued after firing");
    }

    /// Stopping the transport must freeze the step clock exactly
    /// where it is -- no new steps advance while stopped, and nothing
    /// "catches up" in a burst once resumed.
    #[test]
    fn stopped_transport_freezes_step_clock() {
        let (params, mut proc) = new_processor();
        for i in 0..NUM_STEPS {
            params.tracks[0].steps[i].store(true, Ordering::Relaxed);
        }
        params.running.store(false, Ordering::Relaxed);

        let mut buffer = vec![0.0f32; 512 * 2];
        let frozen_at = params.pulse.load(Ordering::Relaxed);
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
            assert_eq!(params.pulse.load(Ordering::Relaxed), frozen_at, "step clock must not advance while stopped");
        }

        params.running.store(true, Ordering::Relaxed);
        proc.process(&mut buffer, 2, 48000.0);
        // Resuming should continue from where it paused (one step
        // forward at most, at 120 BPM/1-16th over one 512-sample
        // block), not burst through every step it "missed" while
        // stopped. `pulse` is monotonic (no longer wraps at 16), so
        // this is now a plain difference, not a modulo trick.
        let after_resume = params.pulse.load(Ordering::Relaxed);
        let advanced = after_resume - frozen_at;
        assert!(advanced <= 1, "expected at most one step of catch-up on resume, advanced by {advanced}");
    }

    /// Step Delay must push a step's hit later rather than firing it
    /// immediately -- observable as the hit sitting in the pending
    /// queue for at least one block before it fires.
    #[test]
    fn step_delay_pushes_hit_later() {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);
        params.tracks[0].step_delay[1].set(0.3);

        let mut buffer = vec![0.0f32; 512 * 2];
        let mut saw_pending = false;
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
            if !proc.pending_fires[0].is_empty() {
                saw_pending = true;
            }
        }
        assert!(saw_pending, "a delayed step should sit in the pending queue for at least one block before firing");
    }

    /// At Humanize 0 (the default), velocity gain must always stay
    /// exactly 1.0 -- no behavior change for patterns that never touch
    /// this knob.
    #[test]
    fn zero_humanize_keeps_gain_at_one() {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);

        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
        }
        assert_eq!(proc.voices[0].current_gain, 1.0);
    }

    /// At full Humanize, velocity gain must actually vary across
    /// triggers, while always staying within the documented clamp.
    #[test]
    fn full_humanize_varies_gain_within_bounds() {
        let (params, mut proc) = new_processor();
        for i in 0..NUM_STEPS {
            params.tracks[0].steps[i].store(true, Ordering::Relaxed);
        }
        params.humanize.set(1.0);

        let mut buffer = vec![0.0f32; 512 * 2];
        let mut saw_non_default_gain = false;
        for _ in 0..200 {
            proc.process(&mut buffer, 2, 48000.0);
            let g = proc.voices[0].current_gain;
            assert!((0.0..=1.5).contains(&g), "gain out of the documented clamp: {g}");
            if (g - 1.0).abs() > 0.01 {
                saw_non_default_gain = true;
            }
        }
        assert!(saw_non_default_gain, "expected humanize to vary velocity gain across many triggers");
    }

    /// At the default 100% probability, an active step must always
    /// trigger -- existing patterns should play exactly as they did
    /// before this feature existed.
    #[test]
    fn full_probability_always_triggers() {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);

        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
        }

        assert!(proc.voices[0].drum.env > 0.0, "step should have triggered the drum voice at 100% probability");
    }

    /// A step's own Step Pitch must combine with the track's base
    /// Pitch at the moment it triggers.
    #[test]
    fn step_pitch_combines_with_track_pitch_at_trigger() {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);
        params.tracks[0].pitch.store(5, Ordering::Relaxed);
        params.tracks[0].step_pitch[1].store(-2, Ordering::Relaxed);

        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
        }

        assert_eq!(proc.voices[0].current_pitch, 3, "expected base Pitch (5) + Step Pitch (-2) = 3");
    }

    /// A different step (not the one with a custom Step Pitch) must
    /// still trigger at the track's plain base pitch.
    #[test]
    fn untouched_step_uses_base_pitch_only() {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);
        params.tracks[0].pitch.store(7, Ordering::Relaxed);
        // Step Pitch for step 1 left at its 0 default.

        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
        }

        assert_eq!(proc.voices[0].current_pitch, 7);
    }

    /// A finer subdivision (more steps per beat) must advance through
    /// the pattern faster at the same BPM -- this is what makes
    /// triplet feels (1/8T, 1/16T, ...) actually differ from straight
    /// subdivisions rather than just being alternate labels.
    #[test]
    fn finer_subdivision_advances_steps_faster() {
        let (params, mut proc) = new_processor();
        params.subdivision.store(0, Ordering::Relaxed); // "1/4": 1 step/beat

        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
        }
        let coarse_step = params.pulse.load(Ordering::Relaxed);

        let (params2, mut proc2) = new_processor();
        params2.subdivision.store(6, Ordering::Relaxed); // "1/32T": 12 steps/beat
        for _ in 0..64 {
            proc2.process(&mut buffer, 2, 48000.0);
        }
        let fine_step = params2.pulse.load(Ordering::Relaxed);

        assert_ne!(coarse_step, fine_step, "different subdivisions should reach different steps in the same real time");
    }

    /// At 0% probability, an active step must never trigger.
    #[test]
    fn zero_probability_never_triggers() {
        let (params, mut proc) = new_processor();
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);
        params.tracks[0].probability.set(0.0);

        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
        }

        assert_eq!(proc.voices[0].drum.env, 0.0, "step must not trigger at 0% probability");
    }

    fn new_app() -> SequencerApp {
        let sensitivity = Arc::new(AtomicF32::new(0.1));
        let nav_speed = Arc::new(AtomicF32::new(1.0)); // 1 tick/step -- deterministic for these tests
        let modbus = Arc::new(ModBus::new());
        let audio_bus = Arc::new(AudioBus::new());
        let mixer_bus = Arc::new(MixerBus::new());
        SequencerApp::new(sensitivity, nav_speed, modbus, audio_bus, mixer_bus)
    }

    fn grid_press(pad: usize) -> Input {
        let mut grid = [false; 16];
        grid[pad] = true;
        Input { grid, ..Default::default() }
    }

    /// Regression test for "selecting a pad turns the sound on and
    /// off" -- entering Grid Edit mode for a track and then pressing
    /// a pad must focus/preview it without ever touching that step's
    /// on/off state.
    #[test]
    fn grid_edit_pad_press_focuses_and_previews_without_toggling() {
        let mut app = new_app();
        app.edit(Selection::GridEdit(0), 1); // turn on for track 0
        assert_eq!(app.grid_edit_track, Some(0));

        app.tick(&grid_press(5));
        assert!(!app.params.tracks[0].steps[5].load(Ordering::Relaxed), "Grid Edit's pad press must not toggle the step on");
        assert_eq!(app.last_touched_step[0], 5, "the pad press should still move focus");
        assert!(app.params.audition_pending[0].load(Ordering::Relaxed), "a pad press in Grid Edit mode should request an audition preview");
        assert_eq!(app.params.audition_step[0].load(Ordering::Relaxed), 5);

        // Pressing the same pad again must not toggle it off either.
        app.tick(&Input::default()); // release
        app.tick(&grid_press(5));
        assert!(!app.params.tracks[0].steps[5].load(Ordering::Relaxed), "a second press must still not toggle the step");
    }

    /// Turning knob1 while in Grid Edit mode must scroll the focused
    /// step (wrapping), not navigate the app's menu -- this is the
    /// "scroll through the pads with a knob" the mode exists for.
    #[test]
    fn grid_edit_knob1_scrolls_focused_step_and_wraps() {
        let mut app = new_app();
        app.kit.menu = true; // Grid Edit's knob moves are a menu-side mode
        app.edit(Selection::GridEdit(0), 1);
        assert_eq!(app.last_touched_step[0], 0);

        app.tick(&Input { knob1: 1, ..Default::default() });
        assert_eq!(app.last_touched_step[0], 1);

        app.tick(&Input { knob1: -1, ..Default::default() });
        assert_eq!(app.last_touched_step[0], 0);

        app.tick(&Input { knob1: -1, ..Default::default() });
        assert_eq!(app.last_touched_step[0], NUM_STEPS - 1, "scrolling back from 0 should wrap to the last step");
    }

    /// Turning knob2 while in Grid Edit mode must change the focused
    /// step's note (Step Pitch) directly -- no need to navigate to a
    /// specific menu leaf first.
    #[test]
    fn grid_edit_knob2_changes_focused_step_note() {
        let mut app = new_app();
        app.kit.menu = true;
        app.edit(Selection::GridEdit(1), 1);
        app.tick(&grid_press(3)); // focus step 3 on track 1

        app.tick(&Input { knob2: 1, ..Default::default() });
        app.tick(&Input { knob2: 1, ..Default::default() });
        app.tick(&Input { knob2: 1, ..Default::default() });
        assert_eq!(app.params.tracks[1].step_pitch[3].load(Ordering::Relaxed), 3);

        // A different, unfocused step must be untouched.
        assert_eq!(app.params.tracks[1].step_pitch[0].load(Ordering::Relaxed), 0);
    }

    /// Pressing knob1 while in Grid Edit mode must exit back to
    /// normal menu/grid behavior -- a subsequent pad press should
    /// toggle on/off again, exactly like before entering the mode.
    #[test]
    fn grid_edit_knob1_press_exits_and_restores_normal_toggling() {
        let mut app = new_app();
        app.kit.menu = true;
        app.edit(Selection::GridEdit(2), 1);
        assert_eq!(app.grid_edit_track, Some(2));

        app.tick(&Input { knob1_press: true, ..Default::default() });
        assert_eq!(app.grid_edit_track, None, "knob1 press should exit Grid Edit mode");

        // Normal navigation runs again, landing back wherever it was;
        // what matters here is that a grid press now toggles on/off.
        app.tick(&grid_press(4));
        assert!(app.params.tracks[app.last_track].steps[4].load(Ordering::Relaxed), "after exiting, a pad press should toggle the step on again");
    }

    /// An audition request must fire regardless of the step's own
    /// on/off state and regardless of whether the transport is
    /// running -- auditioning a note is meant to work even on a step
    /// that's off, or while the sequencer is stopped.
    #[test]
    fn audition_fires_regardless_of_step_state_or_transport() {
        let (params, mut proc) = new_processor();
        params.running.store(false, Ordering::Relaxed);
        params.tracks[0].steps[7].store(false, Ordering::Relaxed); // deliberately off
        params.tracks[0].pitch.store(4, Ordering::Relaxed);
        params.tracks[0].step_pitch[7].store(-1, Ordering::Relaxed);
        params.audition_step[0].store(7, Ordering::Relaxed);
        params.audition_pending[0].store(true, Ordering::Relaxed);

        let mut buffer = vec![0.0f32; 512 * 2];
        proc.process(&mut buffer, 2, 48000.0);

        assert_eq!(proc.voices[0].current_pitch, 3, "expected base Pitch (4) + Step 7's Step Pitch (-1) = 3");
        assert!(!params.audition_pending[0].load(Ordering::Relaxed), "the one-shot audition pulse should be consumed after firing");
    }

    /// A track set to `4x` must hold each step for 4 pulses (not
    /// advance every pulse like the `1x` default), and the step it's
    /// actually holding must match `(pulse / 4) % length` -- the
    /// whole point of Track Rate: stretch a track's steps to cover a
    /// longer span of the same shared clock every other track still
    /// advances against one pulse at a time.
    #[test]
    fn track_rate_stretches_steps_across_multiple_pulses() {
        let (params, mut proc) = new_processor();
        params.tracks[0].rate_div.store(4, Ordering::Relaxed);
        params.tracks[0].length.store(4, Ordering::Relaxed);
        for i in 0..4 {
            params.tracks[0].steps[i].store(true, Ordering::Relaxed);
            params.tracks[0].step_pitch[i].store((i as i32 + 1) * 10, Ordering::Relaxed);
        }

        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
        }

        let pulse = params.pulse.load(Ordering::Relaxed);
        assert!(pulse >= 4, "expected the clock to have crossed at least one 4-pulse step, got pulse={pulse}");
        let expected_step = (pulse / 4) % 4;
        let expected_pitch = expected_step as i32 * 10 + 10;
        assert_eq!(
            proc.voices[0].current_pitch, expected_pitch,
            "at pulse={pulse} a 4x track should be holding step {expected_step} (pulse/4 % length), not the 1x step pulse % length would give"
        );
    }

    /// Two tracks with different Lengths must each wrap at their own
    /// length against the *same* shared clock (`Params::pulse`), not
    /// share one global step index -- that's the whole polymeter
    /// mechanism (see `TrackParams::length`). Verified by checking
    /// each track's `current_pitch` matches the step its own
    /// `pulse % length` formula predicts, independently.
    #[test]
    fn polymeter_tracks_wrap_at_their_own_length_against_shared_pulse() {
        let (params, mut proc) = new_processor();
        params.tracks[0].length.store(2, Ordering::Relaxed);
        params.tracks[0].steps[0].store(true, Ordering::Relaxed);
        params.tracks[0].steps[1].store(true, Ordering::Relaxed);
        params.tracks[0].step_pitch[0].store(10, Ordering::Relaxed);
        params.tracks[0].step_pitch[1].store(20, Ordering::Relaxed);

        params.tracks[1].length.store(4, Ordering::Relaxed);
        for i in 0..4 {
            params.tracks[1].steps[i].store(true, Ordering::Relaxed);
            params.tracks[1].step_pitch[i].store((i as i32 + 1) * 10, Ordering::Relaxed);
        }

        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..64 {
            proc.process(&mut buffer, 2, 48000.0);
        }

        let pulse = params.pulse.load(Ordering::Relaxed);
        assert!(pulse > 0, "clock should have advanced");
        let expected0 = (pulse % 2) as i32 * 10 + 10;
        let expected1 = (pulse % 4) as i32 * 10 + 10;
        assert_eq!(proc.voices[0].current_pitch, expected0, "track 0 (length 2) should be playing step {}", pulse % 2);
        assert_eq!(proc.voices[1].current_pitch, expected1, "track 1 (length 4) should be playing step {}, independently of track 0", pulse % 4);
    }

    /// Soloing a track must silence every other track regardless of
    /// their own Mute state, and un-soloing must restore normal
    /// mute-only gating.
    #[test]
    fn solo_silences_other_tracks_overriding_their_mute_state() {
        // Soloing track 0 should produce *exactly* the same output as
        // explicitly muting tracks 1-3 (with nothing soloed) -- both
        // are "only track 0 reaches the output," just via different
        // controls, and with probability/humanize at their
        // deterministic defaults there's no randomness to blur the
        // comparison. A naive "less energy than the 4-track total"
        // check doesn't actually prove this: track 0's own drum kit
        // might just be louder than the other 3 combined, which would
        // make a same-buffer or "under half" comparison pass or fail
        // for the wrong reason either way.
        let run = |solo_track0: bool, mute_others: bool| {
            let (params, mut proc) = new_processor();
            // Step 1, not 0 -- the shared clock's first tick lands on
            // index 1 (pulse starts at 0 and increments before its
            // first check), same convention every other test here uses.
            for t in 0..NUM_TRACKS {
                params.tracks[t].steps[1].store(true, Ordering::Relaxed);
            }
            params.tracks[0].solo.store(solo_track0, Ordering::Relaxed);
            if mute_others {
                for t in 1..NUM_TRACKS {
                    params.tracks[t].mute.store(true, Ordering::Relaxed);
                }
            }

            let mut buffer = vec![0.0f32; 512 * 2];
            let mut total_energy = 0.0f32;
            for _ in 0..64 {
                proc.process(&mut buffer, 2, 48000.0);
                total_energy += buffer.iter().map(|v| v * v).sum::<f32>();
            }
            total_energy
        };

        let energy_all = run(false, false);
        let energy_track0_muted_others = run(false, true);
        let energy_track0_soloed = run(true, false);

        assert!(energy_track0_muted_others > 0.0, "track 0 alone should still produce output");
        assert!(energy_all > energy_track0_muted_others, "sanity: all 4 tracks should produce more energy than just track 0");
        assert!(
            (energy_track0_soloed - energy_track0_muted_others).abs() < energy_track0_muted_others * 1e-4,
            "soloing track 0 should produce the same output as muting tracks 1-3: solo={energy_track0_soloed}, muted-others={energy_track0_muted_others}"
        );
    }

    /// Randomize Pattern must actually change the step pattern (not a
    /// no-op), and Clear Pattern must turn every step off -- including
    /// undoing whatever Randomize just did.
    #[test]
    fn randomize_and_clear_pattern_actions() {
        let mut app = new_app();
        let before: Vec<bool> = (0..NUM_STEPS).map(|i| app.params.tracks[0].steps[i].load(Ordering::Relaxed)).collect();
        assert!(before.iter().all(|&b| !b), "a fresh track should start with every step off");

        app.reset(Selection::RandomizePattern(0));
        let after_randomize: Vec<bool> = (0..NUM_STEPS).map(|i| app.params.tracks[0].steps[i].load(Ordering::Relaxed)).collect();
        assert!(after_randomize.iter().any(|&b| b), "Randomize Pattern should turn at least one step on");

        app.reset(Selection::ClearPattern(0));
        let after_clear: Vec<bool> = (0..NUM_STEPS).map(|i| app.params.tracks[0].steps[i].load(Ordering::Relaxed)).collect();
        assert!(after_clear.iter().all(|&b| !b), "Clear Pattern should turn every step off, including ones Randomize just set");
    }

    /// Turning Length's knob must clamp to 1..=16 and never go out of
    /// range in either direction.
    #[test]
    fn length_clamps_to_valid_range() {
        let mut app = new_app();
        for _ in 0..20 {
            app.edit(Selection::Length(0), -1);
        }
        assert_eq!(app.params.tracks[0].length.load(Ordering::Relaxed), 1, "should clamp at the minimum, not wrap or go negative");

        for _ in 0..40 {
            app.edit(Selection::Length(0), 1);
        }
        assert_eq!(app.params.tracks[0].length.load(Ordering::Relaxed), NUM_STEPS, "should clamp at the maximum (16)");
    }

    /// The freshly-constructed, untouched `Params` -- the exact state
    /// a brand new app instance starts in -- must default to
    /// stopped. With N apps all loaded (and someday possibly far
    /// more), an app that defaults to *running* is a real risk on
    /// its own, not just an inconvenience.
    #[test]
    fn defaults_to_stopped() {
        let modbus = ModBus::new();
        let audio_bus = AudioBus::new();
        let mixer_bus = MixerBus::new();
        let params = Params::new(&modbus, &audio_bus, &mixer_bus);
        assert!(!params.running.load(Ordering::Relaxed), "Sequencer must start stopped, not running");
    }

    /// The list column's text (at `paramlist::TEXT_SCALE`) must never
    /// reach `grid_x` (370), where the step grid starts -- sample pack
    /// names come straight from real folders on disk (see
    /// `load_samples`), so unlike most of this app's other strings,
    /// nothing here bounds their length. Uses the real, currently-
    /// checked-out `samples/` library (same as `load_samples_builds_
    /// expected_pack_tree`) plus every group expanded, so this checks
    /// the whole column against its real worst case, not a guess.
    #[test]
    fn list_text_never_reaches_the_step_grid() {
        let mut app = new_app();
        app.expanded = [true; NUM_GROUPS];
        for t in 0..NUM_TRACKS {
            app.params.tracks[t].probability.set(0.5); // shows "(50%)" in the group summary
            app.params.tracks[t].solo.store(true, Ordering::Relaxed); // "(solo)"
            app.params.tracks[t].length.store(NUM_STEPS - 1, Ordering::Relaxed); // "[N steps]"
        }

        let rows = app.visible_rows();
        let display_rows: Vec<(String, String)> = rows
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if app.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", app.group_name(*g)), app.group_summary(*g))
                }
                Row::Leaf(sel) => (format!("    {}", app.leaf_name(*sel)), app.leaf_value(*sel)),
            })
            .collect();

        let mut list = ParamList::new();
        let mut fb = FrameBuffer::new();
        list.draw(&mut fb, 16, 44, 24, rows.len(), &display_rows);
        let mut max_x = 0i32;
        for (i, &p) in fb.buffer().iter().enumerate() {
            if p != 0 {
                max_x = max_x.max((i % crate::display::WIDTH) as i32);
            }
        }
        const GRID_X: i32 = 370;
        assert!(max_x < GRID_X, "list text reached x={max_x}, at or past grid_x ({GRID_X})");
    }

    /// Feeds a physical controller's LEDs (see `App::grid_led_overlay`
    /// and `Os::update_leds`): a programmed ("activated") step is
    /// green whether or not the transport is running; the one step
    /// actually sounding right now (the playhead, on an active step,
    /// while running) is red instead; an unprogrammed step is off
    /// even if the playhead happens to be sitting on it, and even
    /// while stopped nothing shows red (a lit red pad implies a beat
    /// that isn't actually playing).
    #[test]
    fn grid_led_overlay_shows_green_for_activated_steps_and_red_for_the_one_actually_playing() {
        use crate::led_output::PadColor;

        let mut app = new_app();
        app.params.tracks[0].steps[3].store(true, Ordering::Relaxed);
        app.params.tracks[0].steps[5].store(true, Ordering::Relaxed);
        app.params.pulse.store(5, Ordering::Relaxed);

        let stopped = app.grid_led_overlay();
        assert_eq!(stopped[3], PadColor::Green, "an activated step must be green even while stopped");
        assert_eq!(stopped[5], PadColor::Green, "the playhead's step must stay green (not red) while stopped -- nothing is actually playing");
        assert_eq!(stopped[0], PadColor::Off, "an unprogrammed step must be off");

        app.toggle_running();
        let running = app.grid_led_overlay();
        assert_eq!(running[3], PadColor::Green, "an activated step not under the playhead stays green");
        assert_eq!(running[5], PadColor::Red, "pulse=5 landing on activated step 5 must turn it red while running");
        assert_eq!(running[0], PadColor::Off, "an unprogrammed step under no playhead stays off");
    }

    /// Switching patterns must save the outgoing pattern's step data
    /// and load the incoming pattern's -- round-tripping back to a
    /// pattern must restore exactly what was there before, and a
    /// pattern never visited before must start empty (not garbage or
    /// a leftover copy of whatever was live before it).
    #[test]
    fn switching_patterns_saves_and_restores_step_data() {
        let mut app = new_app();
        app.params.tracks[0].steps[2].store(true, Ordering::Relaxed);
        app.params.tracks[0].step_pitch[2].store(7, Ordering::Relaxed);

        app.edit(Selection::Pattern, 1);
        assert_eq!(app.params.current_pattern.load(Ordering::Relaxed), 1);
        assert!(!app.params.tracks[0].steps[2].load(Ordering::Relaxed), "a fresh pattern must start with every step off, not inherit the previous one's");

        app.params.tracks[0].steps[9].store(true, Ordering::Relaxed);

        app.edit(Selection::Pattern, -1); // back to pattern 0
        assert_eq!(app.params.current_pattern.load(Ordering::Relaxed), 0);
        assert!(app.params.tracks[0].steps[2].load(Ordering::Relaxed), "pattern 0's step 2 must be restored exactly as left");
        assert_eq!(app.params.tracks[0].step_pitch[2].load(Ordering::Relaxed), 7);
        assert!(!app.params.tracks[0].steps[9].load(Ordering::Relaxed), "pattern 0 must not have picked up pattern 1's step 9");

        app.edit(Selection::Pattern, 1); // forward to pattern 1 again
        assert!(app.params.tracks[0].steps[9].load(Ordering::Relaxed), "pattern 1's step 9 must still be there after round-tripping through pattern 0");
    }

    /// A Song arrangement must advance to the next slot's pattern once
    /// its Repeats count of full bars has played, and loop back to
    /// slot 0 after the last configured slot -- the whole point of
    /// Song mode over just leaving Pattern on one value.
    #[test]
    fn song_mode_advances_through_slots_and_loops() {
        let (params, mut proc) = new_processor();
        // Distinguish pattern 0 from pattern 1 so a switch is
        // observable: pattern 0 (already live) gets step 0 on track 0;
        // pattern 1 gets a *different* step once switched to.
        params.tracks[0].steps[0].store(true, Ordering::Relaxed);

        params.song_slot_pattern[0].store(0, Ordering::Relaxed);
        params.song_slot_repeats[0].store(1, Ordering::Relaxed);
        params.song_slot_pattern[1].store(1, Ordering::Relaxed);
        params.song_slot_repeats[1].store(1, Ordering::Relaxed);
        params.song_length.store(2, Ordering::Relaxed);
        params.song_mode.store(true, Ordering::Relaxed);

        // One full 16-step bar at the default 120 BPM/1-16 subdivision
        // is 2.0s -- 512-frame blocks at 48kHz need ~187.5 of them to
        // cross that; 220 comfortably clears one bar boundary without
        // reaching a second.
        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..220 {
            proc.process(&mut buffer, 2, 48000.0);
        }
        assert_eq!(params.current_pattern.load(Ordering::Relaxed), 1, "one full bar at slot 0's Repeats=1 must advance to slot 1's pattern");
        assert_eq!(params.song_pos.load(Ordering::Relaxed), 1);
        assert!(!params.tracks[0].steps[0].load(Ordering::Relaxed), "pattern 1 must be a fresh pattern, not still showing pattern 0's step 0");

        for _ in 0..220 {
            proc.process(&mut buffer, 2, 48000.0);
        }
        assert_eq!(params.current_pattern.load(Ordering::Relaxed), 0, "after slot 1 (the last of a 2-slot song) the arrangement must loop back to slot 0's pattern");
        assert_eq!(params.song_pos.load(Ordering::Relaxed), 0);
        assert!(params.tracks[0].steps[0].load(Ordering::Relaxed), "looping back to pattern 0 must restore its step 0");
    }

    /// `SamplePlayer::trigger_chop` must confine playback to the
    /// requested slice: it starts partway into the buffer (not at 0,
    /// like a plain `trigger`) and stops at the requested end point
    /// even though the underlying buffer continues past it.
    #[test]
    fn trigger_chop_confines_playback_to_the_requested_slice() {
        let data: Vec<f32> = (0..100).map(|i| i as f32).collect();
        let mut player = SamplePlayer::default();

        player.trigger_chop(0.5, 0.6, data.len()); // frames ~49..~59 of 100
        assert!(player.pos > 40.0 && player.pos < 55.0, "expected pos to start around the 50% mark, got {}", player.pos);

        let mut rendered = 0;
        while player.playing && rendered < 1000 {
            player.render(&data, 48000.0, 48000.0, 0);
            rendered += 1;
        }
        assert!(rendered < 20, "a ~10%-of-buffer chop should stop well before reaching the buffer's natural end, rendered {rendered} frames");
    }

    /// A pad's `pad_pending` flag must actually trigger its resolved
    /// sample -- the same "one-shot fires this block" mechanism every
    /// other trigger path in this app uses (see `audition_pending`).
    /// Uses this project's own real `samples/` directory (like
    /// `load_samples_builds_expected_pack_tree`'s sibling tests), so
    /// pad 0's default (pack 0, type 0, file 0) selection resolves to
    /// a real, decodable sample without any extra setup.
    #[test]
    fn pad_pending_triggers_its_resolved_sample() {
        let (params, mut proc) = new_processor();
        assert!(!params.samples.is_empty(), "expected the real samples/ directory to have at least one sample for this test to mean anything");

        params.pad_sample[0].store(0, Ordering::Relaxed);
        params.pad_pending[0].store(true, Ordering::Relaxed);
        let mut buffer = vec![0.0f32; 512 * 2];
        proc.process(&mut buffer, 2, 48000.0);

        assert!(buffer.iter().any(|&s| s != 0.0), "triggering pad 0 should have produced real audio output");
        assert!(!params.pad_pending[0].load(Ordering::Relaxed), "pad_pending must be consumed (one-shot), not left set");
    }

    /// F2 (see `App::grid_mode_label`/`toggle_grid_mode`) must flip
    /// Pad Perform exactly like browsing to `Selection::PadPerform`
    /// and turning knob2 would -- a shortcut onto the same state, not
    /// a separate flag that could drift out of sync with it.
    #[test]
    fn grid_mode_button_toggles_pad_perform_and_labels_it() {
        let mut app = new_app();
        assert_eq!(app.grid_mode_label(), Some("STEP"), "a fresh app must default to Step mode");

        app.toggle_grid_mode();
        assert!(app.pad_perform, "toggling the grid mode must turn Pad Perform on");
        assert_eq!(app.grid_mode_label(), Some("PAD"));

        // The kit's Controls and Moments layers follow PAD in the F2
        // ring; the pads aren't performing there.
        app.toggle_grid_mode();
        assert!(!app.pad_perform, "toggling again must turn it back off");
        assert_eq!(app.grid_mode_label(), Some("CONTROLS"));
        app.toggle_grid_mode();
        assert_eq!(app.grid_mode_label(), Some("MOMENTS"));
        app.toggle_grid_mode();
        assert!(!app.pad_perform);
        assert_eq!(app.grid_mode_label(), Some("STEP"), "round the ring and back to Step mode");

        // And the menu's Pad Perform row moves the pads too, so the two
        // can't drift apart.
        app.edit(Selection::PadPerform, 1);
        app.tick(&Input::default());
        assert_eq!(app.grid_mode_label(), Some("PAD"));
        app.edit(Selection::PadPerform, -1);
        app.tick(&Input::default());
        assert_eq!(app.grid_mode_label(), Some("STEP"));
    }

    /// While Pad Perform is on and the menu is sitting on a Group row
    /// (not drilled into a specific leaf), knob2 must cycle the
    /// focused pad's sample directly -- the whole point of the
    /// simplified setup flow (see `tick_pad_perform`'s doc comment):
    /// no menu-diving required to assign a pad.
    #[test]
    fn pad_perform_quick_knob2_assigns_a_sample_without_opening_a_menu() {
        let mut app = new_app();
        assert!(app.params.samples.len() >= 2, "expected the real samples/ directory to have at least 2 samples for this test to mean anything");
        app.pad_perform = true;
        assert!(matches!(app.visible_rows().get(app.list.selected), Some(Row::Group(_))), "a fresh app's menu should start on a Group row");

        let input = Input { knob2: 1, ..Default::default() };
        app.tick_pad_perform(&input);
        assert_eq!(app.params.pad_sample[0].load(Ordering::Relaxed), 0, "the first knob2 tick from empty should land on the first real sample");

        app.tick_pad_perform(&input);
        assert_eq!(app.params.pad_sample[0].load(Ordering::Relaxed), 1, "a second tick should advance to the next sample");
    }

    /// `Fill Bank From Here` must spread consecutive samples across
    /// every pad in order, starting from whichever sample is on the
    /// focused pad -- the fast way to load a whole folder of one-shots
    /// without dialing in each of the 16 pads individually.
    #[test]
    fn fill_bank_from_here_spreads_consecutive_samples_across_all_pads() {
        let mut app = new_app();
        let n = app.params.samples.len();
        assert!(n >= 3, "expected the real samples/ directory to have at least 3 samples for this test to mean anything");

        app.params.pad_sample[app.last_touched_pad].store(0, Ordering::Relaxed);
        app.fill_bank_from_here();

        for p in 0..NUM_PADS {
            assert_eq!(app.params.pad_sample[p].load(Ordering::Relaxed), p % n, "pad {p} should hold sample {p} % {n}, wrapping if there are fewer than 16 samples");
            assert_eq!(app.params.pad_start[p].get(), 0.0, "Fill Bank should reset any prior chop, not inherit it");
            assert_eq!(app.params.pad_end[p].get(), 1.0);
        }
    }

    /// Saving then loading a kit (into/from a scratch directory, not
    /// the real project's `kits/`) must round-trip every pad's sample
    /// *by name* -- not by flat index, which the doc comment on `Kit`
    /// explicitly says would be fragile -- plus its chop points and
    /// volume, and must not disturb pads a saved kit never touched
    /// (fewer than 16 real samples means some pads legitimately stay
    /// empty).
    #[test]
    fn saving_and_loading_a_kit_round_trips_by_sample_name() {
        let scratch = ScratchDir::new("kit_round_trip");
        let app = new_app();
        assert!(app.params.samples.len() >= 2, "expected the real samples/ directory to have at least 2 samples for this test to mean anything");

        app.params.pad_sample[0].store(0, Ordering::Relaxed);
        app.params.pad_start[0].set(0.1);
        app.params.pad_end[0].set(0.9);
        app.params.pad_volume[0].set(0.5);
        app.params.pad_sample[1].store(1, Ordering::Relaxed);
        // Pad 2 deliberately left empty (NO_SOURCE) -- must load back
        // empty too, not accidentally pick up something.

        app.save_kit_to(&scratch.0);

        // Scramble the live state so loading is the only thing that
        // could put it back.
        app.params.pad_sample[0].store(crate::audio_bus::NO_SOURCE, Ordering::Relaxed);
        app.params.pad_start[0].set(0.0);
        app.params.pad_end[0].set(1.0);
        app.params.pad_volume[0].set(0.8);
        app.params.pad_sample[1].store(crate::audio_bus::NO_SOURCE, Ordering::Relaxed);

        app.load_kit_from(&scratch.0);

        assert_eq!(app.params.pad_sample[0].load(Ordering::Relaxed), 0, "pad 0's sample must round-trip by name back to the same flat index");
        assert_eq!(app.params.pad_start[0].get(), 0.1);
        assert_eq!(app.params.pad_end[0].get(), 0.9);
        assert_eq!(app.params.pad_volume[0].get(), 0.5);
        assert_eq!(app.params.pad_sample[1].load(Ordering::Relaxed), 1);
        assert_eq!(app.params.pad_sample[2].load(Ordering::Relaxed), crate::audio_bus::NO_SOURCE, "a pad the saved kit never had a sample on must load back empty");
    }

    /// Loading a kit slot that was never saved (no file on disk) must
    /// be a harmless no-op, not a panic -- the same "fail closed"
    /// convention every other missing/invalid on-disk resource in
    /// this app already gets (see `resolve_sample`).
    #[test]
    fn loading_a_never_saved_kit_slot_does_not_panic_or_change_state() {
        let scratch = ScratchDir::new("kit_missing");
        let app = new_app();
        app.params.pad_sample[0].store(0, Ordering::Relaxed);

        app.load_kit_from(&scratch.0); // nothing was ever saved here

        assert_eq!(app.params.pad_sample[0].load(Ordering::Relaxed), 0, "a missing kit file must leave the live pad bank untouched");
    }

    #[test]
    fn opens_on_the_play_view_with_tempo_on_knob_1() {
        let mut app = new_app();
        assert!(app.play_column().is_some(), "play view first");
        let bpm = app.params.bpm.get();
        app.tick(&Input { knob1: 3, ..Default::default() });
        assert!(app.params.bpm.get() > bpm, "knob 1 is tempo on the play view");
        let swing = app.params.swing.get();
        app.tick(&Input { knob2: 3, ..Default::default() });
        assert!(app.params.swing.get() > swing, "knob 2 is swing");
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.play_column().is_none(), "R1 opens the full menu");
    }

    #[test]
    fn step_pads_still_program_the_selected_track_and_the_d_pad_picks_it() {
        let mut app = new_app();
        app.tick(&grid_press(6));
        assert!(app.params.tracks[0].steps[6].load(Ordering::Relaxed), "STEP pads toggle steps as before");
        app.tick(&Input::default());
        app.tick(&Input { navigation_steps: -1, ..Default::default() });
        assert_eq!(app.last_track, 1, "D-pad up = next track");
        app.tick(&grid_press(2));
        assert!(app.params.tracks[1].steps[2].load(Ordering::Relaxed), "the pads now program track 2");
        assert!(!app.params.tracks[0].steps[2].load(Ordering::Relaxed));
        // Per-track knobs follow the selection: knob 1 on the second
        // pair is that track's level.
        let level = app.params.tracks[1].volume.get();
        // SELECT twice: the first pair's second dial, then the second pair
        app.tick(&Input { knob1_press: true, ..Default::default() });
        app.tick(&Input { knob1_press: true, ..Default::default() });
        app.tick(&Input { knob1: -3, ..Default::default() });
        assert!(app.params.tracks[1].volume.get() < level);
        assert_eq!(app.params.tracks[0].volume.get(), 0.8, "other tracks untouched");
        assert_eq!(app.grid_led_overlay()[2], crate::led_output::PadColor::Green, "the LEDs show the selected track's steps");
    }

    #[test]
    fn pad_layer_still_performs_the_pad_bank() {
        let mut app = new_app();
        app.toggle_grid_mode();
        assert!(app.pad_perform);
        app.tick(&grid_press(9));
        assert!(app.params.pad_pending[9].load(Ordering::Relaxed), "a PAD press triggers that pad");
        assert_eq!(app.last_touched_pad, 9);
        assert!(!app.params.tracks[0].steps[9].load(Ordering::Relaxed), "and never touches the steps");
        app.tick(&Input::default());
        assert_eq!(app.grid_led_overlay()[9], crate::led_output::PadColor::Yellow, "the focused pad is marked");
    }

    #[test]
    fn kit_layers_keep_the_pads_off_the_pattern() {
        let mut app = new_app();
        app.toggle_grid_mode();
        app.toggle_grid_mode(); // Controls
        app.tick(&grid_press(5));
        assert!(!app.params.tracks[0].steps[5].load(Ordering::Relaxed));
        assert!(!app.params.pad_pending[5].load(Ordering::Relaxed));
    }
}

/// Builds the app from the shared services (see `AppContext` and
/// registry.rs) -- the one entry point the app registry needs, so this
/// file can be dropped in or removed without editing anything else.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(SequencerApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get()).with_notes(ctx.try_get()))
}
