//! Messages between the UI, the render worker and the device callback.
use rove_runtime::app_host::Id;
use std::sync::atomic::{AtomicBool, AtomicU64};

#[derive(Clone, Debug)]
pub enum Command {
    Launch {
        id: String,
        release: u32,
    },
    Show(Id),
    Home,
    Close(Id),
    /// Slot in the visible encoder bank of the focused app, normalized 0..1.
    Control {
        slot: usize,
        value: f32,
    },
    Page(usize),
    Bank(usize),
    Action(String),
    /// Pads and MIDI play the focused app.
    NoteOn {
        key: u8,
        velocity: u8,
    },
    NoteOff {
        key: u8,
    },
    AllNotesOff,
    MidiCc { channel: u8, number: u8, value: u8, time_us: u64 },
    MidiProgram { channel: u8, program: u8 },
    MidiRealtime { status: u8, time_us: u64 },
    EffectPad { index: u8, pressed: bool },
    Afterimage(AfterimageCommand),
    Strip {
        id: Id,
        level: f32,
        mute: bool,
        solo: bool,
    },
    Master(f32),
    Quit,
}

#[derive(Clone, Debug)]
pub enum AfterimageCommand {
    Select(u8),
    Recall,
    Copy,
    Save,
    Transfer,
    Tap,
    Expression(u8),
    Channel(u8),
    Clock(bool),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AfterimageView {
    pub scene: usize,
    pub variant: usize,
    pub phrase: String,
    pub seconds: f32,
    pub slot: u8,
    pub occupied: bool,
    pub copied: bool,
    pub expression: u8,
    pub channel: u8,
    pub clock: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub id: String,
    pub release: u32,
    pub title: String,
    pub icon: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StripView {
    pub id: Id,
    pub title: String,
    pub running: bool,
    pub level: f32,
    pub mute: bool,
    pub solo: bool,
    pub peak: f32,
    pub focused: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlSlot {
    pub label: String,
    pub value: String,
    pub normalized: f32,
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
    pub afterimage: Option<AfterimageView>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub catalog: Vec<Tile>,
    pub strips: Vec<StripView>,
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
    pub running: AtomicBool,
}
