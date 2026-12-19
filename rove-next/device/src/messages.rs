//! Messages between the UI, the render worker and the device callback.
use rove_runtime::app_host::Id;
use std::sync::atomic::{AtomicBool, AtomicU64};

#[derive(Clone, Debug)]
pub enum Command {
    /// Launch an app into the open set and select it.
    Add {
        id: String,
        release: u32,
    },
    /// Launch an effect and cable `after` into it: the end of a chain.
    AddAfter {
        id: String,
        release: u32,
        after: Id,
    },
    /// Select an app in the set: the inspector and the app screen follow it.
    Select(Id),
    Remove(Id),
    /// Where a module sits on the patch space.
    Move {
        id: Id,
        x: f32,
        y: f32,
    },
    /// A cable: audio when `from` makes sound, modulation into `control`
    /// when `from` is a modulator.
    Link {
        from: Id,
        to: Id,
        control: Option<String>,
        /// The modulator output to use; the first when None.
        output: Option<String>,
    },
    UnlinkAudio {
        from: Id,
        to: Id,
    },
    UnlinkMod {
        to: Id,
        control: String,
    },
    Depth {
        to: Id,
        control: String,
        depth: f32,
    },
    /// Whether this app hears the device's audio input (guitar, mic, line).
    LiveInput {
        id: Id,
        on: bool,
    },
    /// The input device's name, for the screen.
    InputDevice(String),
    /// A pedal's footswitch: bypassed passes its input through untouched.
    Bypass {
        id: Id,
        on: bool,
    },
    /// Add an effect to the end of the pedalboard (input -> pedals -> out);
    /// the first pedal is the one that hears the input.
    AddPedal {
        id: String,
        release: u32,
    },
    /// Take a pedal off the board; its neighbours are cabled together.
    RemovePedal(Id),
    /// Put a looper at the end of the pedalboard if the set has none.
    OpenBusker,
    /// One of the looper's four loops.
    Loop {
        track: usize,
        action: crate::busker::LoopAction,
    },
    LoopLevel {
        track: usize,
        level: f32,
    },
    /// A footswitch was pressed.
    Foot(crate::footswitch::FootAction),
    /// Whether the pads and MIDI play this app.
    Pads {
        id: Id,
        on: bool,
    },
    Mix {
        id: Id,
        level: f32,
        mute: bool,
        solo: bool,
    },
    /// A new rig, entered at once: chains, or a patch space when `patch`.
    NewRig {
        name: String,
        patch: bool,
    },
    /// Go into a rig (None: back to Home).
    EnterRig(Option<u32>),
    EditRig {
        rig: u32,
        name: Option<String>,
        patch: Option<bool>,
    },
    RemoveRig(u32),
    MixRig {
        rig: u32,
        mute: bool,
        solo: bool,
    },
    /// The pads play this app alone (opening an app does this).
    PlayPads(Id),
    /// Studio: the pads launch clips (a 4x4 window on the clip grid, its
    /// top-left at instrument `row`, clip `clip`), or play again (None).
    LaunchPads(Option<LaunchPads>),
    /// Studio: when a clip command lands: 0 next bar, 1 next beat, 2 at once.
    Launch(u8),
    /// PLAY: an app's arpeggiator settings (`on: false` switches it off).
    Arp {
        app: Id,
        settings: crate::arp::Settings,
    },
    /// Studio: tempo in BPM, record length in bars, the click.
    Tempo(f64),
    Bars(u32),
    Click(bool),
    /// Studio: one clip of an instrument (its recorder is made when needed).
    Clip {
        source: Id,
        clip: usize,
        action: crate::studio::ClipAction,
    },
    /// Studio: play clip `n` of every instrument that has one, from the
    /// next bar; `None` stops every clip.
    Scene(Option<usize>),
    /// Studio: write an app's control moves into looping lanes.
    Write {
        app: Id,
        on: bool,
    },
    ClearWrite(Id),
    /// Studio: a new empty lane for control `key` of `app`, on `source`'s
    /// track, or on one of its clips.
    AddLane {
        source: Id,
        clip: Option<usize>,
        app: Id,
        key: String,
    },
    /// Draw a straight stroke on a lane: (x, value) to (x, value), 0..1.
    DrawLane {
        lane: u32,
        from: (f32, f32),
        to: (f32, f32),
    },
    EraseLane {
        lane: u32,
        from: f32,
        to: f32,
    },
    LaneBars {
        lane: u32,
        bars: u32,
    },
    RemoveLane(u32),
    /// Studio: add an effect after the track's clips.
    AddTrackFx {
        source: Id,
        id: String,
        release: u32,
    },
    /// Studio: add a modulator on `source`'s track, into `control` of `to`.
    AddTrackMod {
        source: Id,
        id: String,
        release: u32,
        to: Id,
        control: String,
    },
    /// Studio: while `clip` plays, track effect `fx` is on (Some(true)),
    /// off (Some(false)), or as the track leaves it (None).
    ClipFx {
        source: Id,
        clip: usize,
        fx: Id,
        on: Option<bool>,
    },
    /// Open an app on its own, from the app browser: a rig of one.
    AddAlone {
        id: String,
        release: u32,
    },
    /// One of an app's four quick controls, normalized 0..1.
    Macro {
        id: Id,
        index: usize,
        value: f32,
    },
    /// Make sure the set has the DJ app (two decks and a mixer).
    OpenDj,
    /// Read a file into a deck, in the background.
    DjLoad {
        deck: usize,
        path: std::path::PathBuf,
    },
    /// A momentary deck command (rove-audio dj PLAY, CUE, NUDGE, SEEK,
    /// LOOP) with its value.
    DjCommand {
        deck: usize,
        what: u32,
        value: f32,
    },
    /// A saved DJ control by key (tempo_a, low_b, crossfader...), in its
    /// own units.
    DjControl {
        key: String,
        value: f32,
    },
    /// Read the music folder again.
    DjRescan,
    /// The DJ screen is showing (Some) and what its pads do, or it closed.
    DjPads(Option<DjPads>),
    SaveSet(String),
    LoadSet(String),
    /// Close every app and start an empty set.
    NewSet,
    /// Replace the open set with a generated session of this many apps
    /// (`session_gen`): for trying the shell at 5, 20, 50 or 100 apps.
    Session(usize),
    /// Show any instance (a slot's effect, say) on the full-app screen.
    Show(Id),
    /// Slot in the visible encoder bank of the focused app, normalized 0..1.
    Control {
        slot: usize,
        value: f32,
    },
    Page(usize),
    Bank(usize),
    Action(String),
    /// Pads and MIDI play the selected slot and every linked slot.
    NoteOn {
        key: u8,
        velocity: u8,
    },
    NoteOff {
        key: u8,
    },
    AllNotesOff,
    Master(f32),
    Quit,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RigView {
    pub id: u32,
    pub name: String,
    pub patch: bool,
    pub single: bool,
    /// Its apps, in the order they were added.
    pub apps: Vec<Id>,
    /// Every app in it muted / soloed.
    pub mute: bool,
    pub solo: bool,
    pub peak: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub id: String,
    pub release: u32,
    pub title: String,
    pub icon: String,
    /// "synth" sources fill slots, "effect" goes into a slot's inserts and
    /// "modulator" makes control signals only.
    pub kind: String,
    /// Picker group, see `category::of`.
    pub category: String,
    /// One line on what it is for, see `about::describe`.
    pub about: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModuleView {
    pub id: Id,
    /// Its rig, and whether it is soloed.
    pub rig: u32,
    pub solo: bool,
    /// The installed app's id, for its catalog entry (group, colour).
    pub app: String,
    pub title: String,
    /// "sound", "effect" or "modulator".
    pub kind: String,
    pub about: String,
    pub x: f32,
    pub y: f32,
    pub pads: bool,
    pub level: f32,
    pub mute: bool,
    pub selected: bool,
    pub peak: f32,
    pub macros: Vec<ControlSlot>,
    /// The shape the shell draws for it, from the app's profile: "sound",
    /// "effect", "modulator", "sequencer", "performance" or "utility".
    pub shape: String,
    /// Controls a modulation cable can drive: (key, label).
    pub targets: Vec<(String, String)>,
    /// A modulator's control outputs, in order (a Quad Slope has four).
    pub outputs: Vec<String>,
    /// Each output's recent shape, oldest first (-1..1), in output order.
    pub scopes: Vec<Vec<f32>>,
    /// What the box draws from its signal: "scope" (modulator outputs),
    /// "filter" (spectrum and cutoff), "levels" (effect in/out history),
    /// "loops" (looper rings) or "wave" (a sound's waveform).
    pub visual: String,
    /// The output waveform, trigger-aligned (-1..1).
    pub wave: Vec<f32>,
    /// Output spectrum, log bands 0..1, for filters.
    pub spectrum: Vec<f32>,
    /// A filter's live cutoff on the spectrum's axis (0..1) and in Hz.
    pub cutoff: Option<(f32, f32)>,
    /// (input, output) peak history, oldest first.
    pub levels: Vec<(f32, f32)>,
    /// The looper's tracks: (status, position 0..1).
    pub loops: Vec<(String, f32)>,
    pub audio_in: bool,
    /// Hears the device's audio input.
    pub live_input: bool,
    pub bypass: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckView {
    pub title: String,
    pub loaded: bool,
    pub loading: bool,
    pub playing: bool,
    /// Seconds into the track, its length, and the cue point.
    pub position: f32,
    pub duration: f32,
    pub cue: f32,
    pub looping: bool,
    /// The channel's post-fader level.
    pub peak: f32,
    /// Tempo offset in percent, as playing (sync moves it).
    pub tempo: f32,
    /// BPM as playing; 0 when the track has no beat grid.
    pub bpm: f32,
    /// Camelot key ("8A"), empty when not detected.
    pub key: String,
    pub synced: bool,
    /// Running beat loop in beats, 0 when none.
    pub loop_beats: f32,
    /// Beats since the first downbeat, when there is a grid.
    pub beat: Option<f32>,
    /// Beat lines in the zoomed view: (0..1 across, bar line).
    pub beat_lines: Vec<(f32, bool)>,
    /// High, mid, low in dB.
    pub eq: [f32; 3],
    pub filter: f32,
    pub fader: f32,
    /// Hot cues 1..8 in seconds.
    pub hot: [Option<f32>; 8],
    /// Beat length in track seconds at the track's own tempo; 0 without a grid.
    pub period: f32,
    /// The chopped region's start in seconds, its slice under the head and
    /// the pad held (1..16, 0 none), and its 16 beats of low/mid/high.
    pub chop: Option<f32>,
    pub slice_now: u8,
    pub slice_held: u8,
    pub chop_bands: [Vec<f32>; 3],
    /// Low, mid, high energy (0..1): the whole track, and around the head.
    pub overview: [Vec<f32>; 3],
    pub zoom: [Vec<f32>; 3],
}

/// What the hardware pads do while the DJ screen shows: the pad grid's
/// base note (bottom-left pad) and each deck's pad mode (`dj::pads`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DjPads {
    pub base: i32,
    pub modes: [u8; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LaunchPads {
    pub base: i32,
    pub row: usize,
    pub clip: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoopView {
    /// "empty", "recording", "playing", "overdubbing" or "stopped".
    pub status: String,
    /// Where playback is in the loop, 0..1.
    pub position: f32,
    /// The loop's length (while recording: how much is recorded).
    pub seconds: f32,
    pub can_undo: bool,
    pub level: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CableView {
    pub from: Id,
    pub to: Id,
    /// "audio" or "mod".
    pub kind: String,
    /// The modulated control's key and label; empty for audio.
    pub control: String,
    pub label: String,
    pub depth: f32,
    /// The modulator output the cable leaves from; empty for audio.
    pub output: String,
    /// The cable's signal right now, for drawing it alive: depth times the
    /// output for modulation, the source's peak level for audio.
    pub signal: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlSlot {
    /// The control's key, as lanes and cables name it.
    pub key: String,
    pub label: String,
    pub value: String,
    pub normalized: f32,
    /// Where a modulation cable is moving the control right now (0..1),
    /// or None when nothing modulates it.
    pub live: Option<f32>,
    /// The span the cable can move it across (0..1), depth either side.
    pub range: Option<(f32, f32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppView {
    pub instance: Id,
    pub title: String,
    pub pages: Vec<String>,
    pub page: usize,
    pub bank: usize,
    pub banks: usize,
    pub controls: Vec<ControlSlot>,
    pub actions: Vec<(String, String)>,
}

/// The studio: clock, record length, and a row per instrument.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudioView {
    pub bpm: f64,
    pub bar: u64,
    pub beat: u64,
    pub bars: u32,
    pub click: bool,
    pub launch: u8,
    /// Clips hold audio at this tempo: changing it would put them out of time.
    pub tempo_locked: bool,
    pub rows: Vec<StudioRow>,
    /// Every modulation lane.
    pub lanes: Vec<crate::lanes::LaneView>,
    /// Per-clip effect switches.
    pub clip_fx: Vec<ClipFx>,
}

/// While `clip` of `source` plays, effect `fx` is switched `on`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipFx {
    pub source: Id,
    pub clip: usize,
    pub fx: Id,
    pub on: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudioRow {
    pub source: Id,
    pub recorder: Option<Id>,
    pub clips: [crate::studio::ClipView; crate::studio::CLIPS],
    pub writing: bool,
    /// Lanes on this track (its own and its clips').
    pub lanes: usize,
    /// The track's effects, after its clips, in order.
    pub fx: Vec<Id>,
    /// Everything the instrument's audio goes through, itself first.
    pub chain: Vec<Id>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub catalog: Vec<Tile>,
    pub modules: Vec<ModuleView>,
    pub cables: Vec<CableView>,
    pub set_name: String,
    /// The set read as chains: each starts at an app no audio cable feeds
    /// and follows its first outgoing cable. Modulators are not in chains.
    pub chains: Vec<Vec<Id>>,
    /// Keys held right now from the pads, MIDI or the computer keyboard:
    /// the pads light these.
    pub held: Vec<u8>,
    /// The audio input: its device ("" when there is none) and its level.
    pub input_device: String,
    pub input_peak: f32,
    /// The pedalboard: from the app that hears the input along its cables.
    pub pedals: Vec<Id>,
    /// Busker's looper and its loops, when the set has one.
    pub looper: Option<Id>,
    pub loops: Vec<LoopView>,
    /// The first loop's length in seconds: later loops are whole multiples.
    pub loop_base: f32,
    /// The DJ app in the set, its decks, crossfader and the music library.
    pub dj: Option<Id>,
    pub decks: Vec<DeckView>,
    pub dj_pads: Option<DjPads>,
    pub launch_pads: Option<LaunchPads>,
    /// Every app with an arpeggiator set up, and its settings.
    pub arps: Vec<(Id, crate::arp::Settings)>,
    /// Every rig of the set, in the order they were made, and the one the
    /// person is in (None on Home).
    pub rigs: Vec<RigView>,
    pub current_rig: Option<u32>,
    pub studio: StudioView,
    pub crossfader: f32,
    pub library: Vec<(String, std::path::PathBuf)>,
    pub music_dir: String,
    pub sets: Vec<String>,
    pub master: f32,
    pub app: Option<AppView>,
    pub blocks: u64,
    /// Device callbacks that found the ring empty (filled with silence).
    pub underruns: u64,
    /// Blocks whose render alone took longer than the 2.667 ms block period.
    pub late_blocks: u64,
    pub worst_render_us: u64,
    pub error: Option<String>,
}

/// Shared counters the device callback writes without locking.
#[derive(Default)]
pub struct DeviceCounters {
    pub underruns: AtomicU64,
    /// Blocks rendered without a full block of audio input.
    pub input_dropouts: AtomicU64,
    /// Input frames lost because the render thread fell behind.
    pub input_overruns: AtomicU64,
    pub running: AtomicBool,
}
