//! Messages between the UI, the render worker and the device callback.
use rove_runtime::app_host::Id;
use std::sync::atomic::{AtomicBool, AtomicU64};

#[derive(Clone, Debug)]
pub enum Command {
    /// Add a sound source to a new Rack slot and select it.
    AddSlot {
        id: String,
        release: u32,
    },
    /// Select a slot: the pads play it and the app screen shows it.
    Select(usize),
    RemoveSlot(usize),
    /// Replace a slot's engine, keeping its effects and mix.
    Swap {
        slot: usize,
        id: String,
        release: u32,
    },
    AddInsert {
        slot: usize,
        id: String,
        release: u32,
    },
    RemoveInsert {
        slot: usize,
        position: usize,
    },
    /// One of a slot's Rack macros, normalized 0..1.
    Macro {
        slot: usize,
        index: usize,
        value: f32,
    },
    SlotMix {
        slot: usize,
        level: f32,
        mute: bool,
    },
    Link {
        slot: usize,
        linked: bool,
    },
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
pub struct InsertView {
    pub id: Id,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlotView {
    pub source: Id,
    pub title: String,
    pub macros: Vec<ControlSlot>,
    pub inserts: Vec<InsertView>,
    pub level: f32,
    pub mute: bool,
    pub linked: bool,
    pub selected: bool,
    pub peak: f32,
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
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub catalog: Vec<Tile>,
    pub slots: Vec<SlotView>,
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
