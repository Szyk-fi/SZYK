//! The real Mutable Instruments Clouds granular processor (see
//! src/clouds_ffi.rs and vendor/eurorack/clouds), not an approximation
//! -- same treatment as Plaits. Unlike Plaits (a voice that generates
//! sound from a note), Clouds is a *processor*: it granulates an
//! incoming audio signal. Since this sim has no microphone input, that
//! signal comes from the shared AudioBus (see audio_bus.rs) instead --
//! an **input mixer** blends together the live output of any other app
//! that publishes to the bus (Plaits, Sequencer, Anemone), each with its
//! own level, before feeding the result into the granular engine.
//! Those mixer levels are themselves modulation targets (see
//! modbus.rs), same as every other continuous knob here.
//!
//! Real Clouds' 4 playback modes (Granular/Stretch/Looping Delay/
//! Spectral), Position/Size/Pitch/Density/Texture/Dry-Wet/Spread/
//! Feedback/Reverb, and Freeze/Trigger are all here and all real --
//! `granular.overlap`/`window_shape` aren't exposed because the real
//! engine derives them itself from Density/Texture (not a
//! simplification on our part, that's how the actual hardware panel
//! works too: those aren't separate knobs there either).

use crate::app::play_kit::{self as kit, KitConfig, Knob, Layer, PlayHost, PlayKit, Routes, Throw};
use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clouds_ffi::{CloudsParams, Granulator};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::paramlist::ParamList;
use crate::util::{accelerate, AtomicF32};
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Line, PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Fixed capacity for input slots -- storage only; how many are
/// actually shown/used follows `AudioBus::len()` live (see
/// `group_leaves`), the same way Pam's/Anemone query `ModBus` live
/// rather than snapshotting a count at construction (apps register
/// into these buses in an order this app can't control, and more can
/// be dropped into `apps/` later). This just needs to comfortably
/// exceed however many audio-producing apps ever actually exist --
/// it was 8 and silently dropped any app registered after the 8th
/// (alphabetically, that already meant losing Tape and Voltage) from
/// this app's input list. Bumped with real headroom rather than to
/// exactly today's count, so the next few apps someone adds don't
/// quietly hit the same ceiling again.
const MAX_INPUTS: usize = 128;
/// Where Density starts and resets to. The firmware (granular_processor.cc) has a dead zone from 0.47 to 0.53 where
/// the grain overlap is zero: no grain is ever seeded, so a fresh Clouds fed audio made no sound at all. 0.35 sits
/// below it, on the steady (deterministic) side, with a quarter overlap.
const DEFAULT_DENSITY: f32 = 0.35;
/// Stock Clouds' four playback modes.
const PLAYBACK_MODE_NAMES: [&str; 4] = ["Granular", "Stretch", "Looping Delay", "Spectral"];
/// Clouds Parasite (Matthias Puech) keeps those four and adds Oliverb and Resonestor.
const PARASITE_MODE_NAMES: [&str; 6] = ["Granular", "Stretch", "Looping Delay", "Spectral", "Oliverb", "Resonestor"];
/// Julius Kammerl's Clouds (2017) has Spectral Cloud as its fourth mode and adds a beat-repeat (the stock Spectral is a different
/// processor, so the names are the firmware's own).
const KAMMERL_MODE_NAMES: [&str; 5] = ["Granular", "Stretch", "Looping Delay", "Spectral Cloud", "Beat Repeat"];
/// The firmwares this app can run (see `clouds_ffi::FIRMWARES`).
const FIRMWARE_NAMES: [&str; 3] = crate::clouds_ffi::FIRMWARES;

fn mode_names(firmware: u32) -> &'static [&'static str] {
    match firmware {
        1 => &PARASITE_MODE_NAMES,
        2 => &KAMMERL_MODE_NAMES,
        _ => &PLAYBACK_MODE_NAMES,
    }
}
const MONITOR_LEN: usize = 150;

fn bump(value: &AtomicF32, delta: i32, sensitivity: f32, min: f32, max: f32) {
    let next = (value.get() + accelerate(delta) * sensitivity * (max - min) * 0.05).clamp(min, max);
    value.set(next);
}

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Input,
    PlaybackMode,
    Firmware,
    Reverse,
    Position,
    Size,
    Pitch,
    Density,
    Texture,
    DryWet,
    Spread,
    Feedback,
    Reverb,
    Freeze,
    Trigger,
}

#[derive(Clone, Copy)]
enum Row {
    /// STOP SOUND: a row after the last group that asks the runtime to stop this app (`app::request_stop`). It has no control id.
    Stop,
    Group(usize),
    Leaf(Selection),
}

const NUM_GROUPS: usize = 4;

fn group_name(g: usize) -> &'static str {
    match g {
        0 => "Mixer",
        1 => "Grain",
        2 => "Output",
        // Not just "Mode" -- it also holds Freeze and Trigger, both
        // playback-transport actions rather than settings, so a name
        // that covers all three reads less confusingly than one that
        // only describes the first leaf.
        _ => "Playback",
    }
}

struct Params {
    input_levels: Vec<AtomicF32>,
    ext_input_level: Vec<Arc<AtomicF32>>,
    playback_mode: AtomicU32,
    /// 0 stock, 1 Parasite. The audio thread crossfades when it changes.
    firmware: AtomicU32,
    /// Parasite only: grains play backwards.
    reverse: AtomicBool,
    position: AtomicF32,
    size: AtomicF32,
    pitch: AtomicF32,
    density: AtomicF32,
    texture: AtomicF32,
    dry_wet: AtomicF32,
    stereo_spread: AtomicF32,
    feedback: AtomicF32,
    reverb: AtomicF32,
    freeze: AtomicBool,
    /// Edge-triggered: the UI sets this true, the audio thread reads
    /// and clears it back to false after firing one grain.
    trigger: AtomicBool,
    ext_position: Arc<AtomicF32>,
    ext_size: Arc<AtomicF32>,
    ext_pitch: Arc<AtomicF32>,
    ext_density: Arc<AtomicF32>,
    ext_texture: Arc<AtomicF32>,
    ext_dry_wet: Arc<AtomicF32>,
    ext_feedback: Arc<AtomicF32>,
    ext_reverb: Arc<AtomicF32>,
    ext_freeze: Arc<AtomicF32>,
    /// "Clouds: Trig": a rising edge fires the engine's trigger, like the Trigger pad.
    jacks: crate::modbus::ModuleJacks,
    monitor_history: Mutex<VecDeque<f32>>,
    /// The engine's live grains for the screen (count, grains), written by the audio thread with try_lock.
    grain_view: Mutex<(usize, [crate::clouds_ffi::GrainView; crate::clouds_ffi::MAX_GRAINS])>,
    /// This app's rendered mono output, republished every block for
    /// another app (Prism) to tap -- see audio_bus.rs. Clouds didn't
    /// publish this before; it produces real audible output just
    /// like every other source app, so it should be tappable/mixable
    /// the same way.
    bus_out: Arc<Mutex<Vec<f32>>>,
    /// This app's channel fader in the Mixer app, plus its own
    /// modulation input -- see mixer_bus.rs.
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
}

impl Params {
    /// The playback mode as the running firmware has it (a stock Clouds has no Oliverb or Resonestor).
    fn mode(&self) -> usize {
        let names = mode_names(self.firmware.load(Ordering::Relaxed));
        (self.playback_mode.load(Ordering::Relaxed) as usize).min(names.len() - 1)
    }

    fn new(modbus: &ModBus, audio_bus: &AudioBus, mixer_bus: &MixerBus) -> Self {
        let (mix_level, ext_mix_level) = mixer_bus.register("Clouds", modbus);
        Self {
            input_levels: (0..audio_bus.len().saturating_add(1).max(MAX_INPUTS)).map(|_| AtomicF32::new(0.0)).collect(),
            ext_input_level: (0..audio_bus.len().saturating_add(1).max(MAX_INPUTS)).map(|i| modbus.register(format!("Clouds: Input {} Level", i + 1))).collect(),
            playback_mode: AtomicU32::new(0),
            firmware: AtomicU32::new(0),
            reverse: AtomicBool::new(false),
            position: AtomicF32::new(0.5),
            size: AtomicF32::new(0.5),
            pitch: AtomicF32::new(0.0),
            density: AtomicF32::new(DEFAULT_DENSITY),
            texture: AtomicF32::new(0.5),
            dry_wet: AtomicF32::new(1.0),
            stereo_spread: AtomicF32::new(0.0),
            feedback: AtomicF32::new(0.0),
            reverb: AtomicF32::new(0.0),
            freeze: AtomicBool::new(false),
            trigger: AtomicBool::new(false),
            ext_position: modbus.register("Clouds: Position"),
            ext_size: modbus.register("Clouds: Size"),
            ext_pitch: modbus.register("Clouds: Pitch"),
            ext_density: modbus.register("Clouds: Density"),
            ext_texture: modbus.register("Clouds: Texture"),
            ext_dry_wet: modbus.register("Clouds: Dry/Wet"),
            ext_feedback: modbus.register("Clouds: Feedback"),
            ext_reverb: modbus.register("Clouds: Reverb"),
            ext_freeze: modbus.register("Clouds: Freeze Gate"),
            jacks: crate::modbus::ModuleJacks::register(modbus, "Clouds", crate::modbus::jack::TRIG),
            monitor_history: Mutex::new(VecDeque::with_capacity(MONITOR_LEN)),
            grain_view: Mutex::new((0, [crate::clouds_ffi::GrainView::default(); crate::clouds_ffi::MAX_GRAINS])),
            bus_out: audio_bus.register("Clouds"),
            mix_level,
            ext_mix_level,
        }
    }
}

pub struct CloudsApp {
    params: Arc<Params>,
    sensitivity: Arc<AtomicF32>,
    nav_speed: Arc<AtomicF32>,
    audio_bus: Arc<AudioBus>,
    list: ParamList,
    expanded: [bool; NUM_GROUPS],
    /// The shared play view (play_kit.rs).
    kit: PlayKit,
}

/// The play view's controls, most important first: the real panel's
/// grain knobs (Position/Size, Density/Texture) on the first two knob
/// pairs, Pitch and Dry/Wet next, then the blend parameters, Freeze, the
/// playback mode and the Trigger action on the upper pads. The input
/// mixer's per-source levels stay menu-only -- they're routing.
const CONTROLS: [(Selection, &str); 14] = [
    (Selection::Position, "Position"),
    (Selection::Size, "Size"),
    (Selection::Density, "Density"),
    (Selection::Texture, "Texture"),
    (Selection::Pitch, "Pitch"),
    (Selection::DryWet, "Dry/Wet"),
    (Selection::Feedback, "Feedback"),
    (Selection::Reverb, "Reverb"),
    (Selection::Spread, "Spread"),
    (Selection::Freeze, "Freeze"),
    (Selection::PlaybackMode, "Mode"),
    (Selection::Trigger, "Trigger"),
    // Last, so the knobs and pads above keep their places. Saved with the patch like the rest.
    (Selection::Firmware, "Firmware"),
    (Selection::Reverse, "Reverse"),
];
const C_MODE: usize = 10;
/// Pitch's knob range, the same bounds `edit` and the processor clamp to.
const PITCH_RANGE: f32 = 48.0;

/// A Pitch throw target: `st` semitones as a 0..1 knob position.
fn pitch_norm(st: f32) -> f32 {
    (st + PITCH_RANGE) / (2.0 * PITCH_RANGE)
}

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "clouds",
        // Clouds never used the pads, so the first layer is Throws.
        layers: vec![Layer::Throws, Layer::Controls, Layer::Moments],
        hero: vec![[0, 1], [2, 3], [4, 5], [6, 7]],
        // The four playback modes are four different instruments.
        browse: Some(C_MODE),
        // Stick: Position (where in the buffer) and Size, the two knobs
        // a Clouds player rides most. Hands: Density and Texture. Pitch
        // is left off: half the stick's travel would be 48 semitones.
        routes: Routes { stick_x: Some(0), stick_y: Some(1), hand_l: Some(2), hand_r: Some(3) },
        throws: vec![
            Throw { control: 9, to: 1.0, label: "FREEZE" },
            Throw { control: 4, to: pitch_norm(12.0), label: "OCT UP" },
            Throw { control: 4, to: pitch_norm(-12.0), label: "OCT DN" },
            Throw { control: 1, to: 0.0, label: "TINY" },
            Throw { control: 1, to: 1.0, label: "HUGE" },
            Throw { control: 2, to: 1.0, label: "DENSE" },
            Throw { control: 6, to: 1.0, label: "FEEDBACK" },
            Throw { control: 7, to: 1.0, label: "REVERB" },
        ],
        midi_to_pads: true,
        own_expression: false,
    }
}

// --- Clouds' own palette: pale sky blue on a light ground, not a
// device-wide theme -- airy and drifting, the opposite of a dark
// instrument screen, matching this app's own name and character. ---

const CLOUDS_BG: Rgb565 = Rgb565::new(21, 47, 25);
const CLOUDS_TITLE: Rgb565 = Rgb565::new(3, 10, 7);
const CLOUDS_ACCENT: Rgb565 = Rgb565::new(5, 20, 16);
const CLOUDS_DIM: Rgb565 = Rgb565::new(7, 18, 10);
const CLOUDS_FROZEN: Rgb565 = Rgb565::new(9, 20, 20);
const CLOUDS_MIDLINE: Rgb565 = Rgb565::new(20, 40, 26);

impl CloudsApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> Self {
        Self {
            params: Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus)),
            sensitivity,
            nav_speed,
            audio_bus,
            list: ParamList::new(),
            expanded: [true; NUM_GROUPS],
            kit: PlayKit::new(kit_config(), !cfg!(test)),
        }
    }

    fn source_count(&self) -> usize {
        self.audio_bus.len().min(self.params.input_levels.len())
    }

    /// The one source Clouds listens to (the first that is on), like an input select.
    fn input_choice(&self) -> Option<usize> {
        (0..self.source_count()).find(|&i| self.audio_bus.is_live(i) && self.params.input_levels[i].get() > 0.0)
    }

    /// Listen to exactly one source (or none).
    fn select_input(&self, choice: Option<usize>) {
        for i in 0..self.source_count() {
            self.params.input_levels[i].set(if Some(i) == choice { 1.0 } else { 0.0 });
        }
    }

    /// Step through none, source 1, source 2, ... and round again.
    fn step_input(&self, step: i32) {
        // A freed source (its copy was deleted) is never offered: it would read as an empty name and play nothing.
        let live: Vec<bool> = (0..self.source_count()).map(|i| self.audio_bus.is_live(i)).collect();
        let cur = self.input_choice().unwrap_or(crate::audio_bus::NO_SOURCE);
        let mut next = cur;
        for _ in 0..step.unsigned_abs() {
            next = crate::audio_bus::cycle_live(next, step.signum(), &live);
        }
        self.select_input(if next == crate::audio_bus::NO_SOURCE { None } else { Some(next) });
    }

    fn group_leaves(&self, g: usize) -> Vec<Selection> {
        match g {
            0 => vec![Selection::Input],
            1 => vec![Selection::Position, Selection::Size, Selection::Pitch, Selection::Density, Selection::Texture],
            2 => vec![Selection::DryWet, Selection::Spread, Selection::Feedback, Selection::Reverb],
            _ if self.params.firmware.load(Ordering::Relaxed) == 1 => vec![Selection::Firmware, Selection::PlaybackMode, Selection::Reverse, Selection::Freeze, Selection::Trigger],
            _ => vec![Selection::Firmware, Selection::PlaybackMode, Selection::Freeze, Selection::Trigger],
        }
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
        rows.push(Row::Stop);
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
                Row::Stop => None,
            })
            .collect()
    }

    fn leaf_name(&self, sel: Selection) -> String {
        match sel {
            Selection::Input => "Input".into(),
            Selection::PlaybackMode => "Mode".into(),
            Selection::Firmware => "Firmware".into(),
            Selection::Reverse => "Reverse".into(),
            Selection::Position => "Position".into(),
            Selection::Size => "Size".into(),
            Selection::Pitch => "Pitch".into(),
            Selection::Density => "Density".into(),
            Selection::Texture => "Texture".into(),
            Selection::DryWet => "Dry/Wet".into(),
            Selection::Spread => "Spread".into(),
            Selection::Feedback => "Feedback".into(),
            Selection::Reverb => "Reverb".into(),
            Selection::Freeze => "Freeze".into(),
            Selection::Trigger => "Trigger".into(),
        }
    }

    fn leaf_value(&self, sel: Selection) -> String {
        match sel {
            Selection::Input => match self.input_choice() {
                Some(i) => self.audio_bus.source_name(i),
                None => "none".into(),
            },
            Selection::PlaybackMode => mode_names(self.params.firmware.load(Ordering::Relaxed))[self.params.mode()].to_string(),
            Selection::Firmware => FIRMWARE_NAMES[(self.params.firmware.load(Ordering::Relaxed) as usize).min(FIRMWARE_NAMES.len() - 1)].to_string(),
            Selection::Reverse => {
                if self.params.firmware.load(Ordering::Relaxed) != 1 { "Parasite only".into() } else if self.params.reverse.load(Ordering::Relaxed) { "on".into() } else { "off".into() }
            }
            Selection::Position => format!("{:.2}", self.params.position.get()),
            Selection::Size => format!("{:.2}", self.params.size.get()),
            Selection::Pitch => format!("{:+.1} st", self.params.pitch.get()),
            Selection::Density => format!("{:.2}", self.params.density.get()),
            Selection::Texture => format!("{:.2}", self.params.texture.get()),
            Selection::DryWet => format!("{:.2}", self.params.dry_wet.get()),
            Selection::Spread => format!("{:.2}", self.params.stereo_spread.get()),
            Selection::Feedback => format!("{:.2}", self.params.feedback.get()),
            Selection::Reverb => format!("{:.2}", self.params.reverb.get()),
            Selection::Freeze => {
                if self.params.freeze.load(Ordering::Relaxed) { "frozen".into() } else { "off".into() }
            }
            Selection::Trigger => "hold SELECT".into(),
        }
    }

    fn group_summary(&self, g: usize) -> String {
        match g {
            0 => {
                match self.input_choice() {
                    Some(i) => self.audio_bus.source_name(i),
                    None => "none".into(),
                }
            }
            1 => format!("pos {:.2}", self.params.position.get()),
            2 => format!("wet {:.2}", self.params.dry_wet.get()),
            _ => mode_names(self.params.firmware.load(Ordering::Relaxed))[self.params.mode()].to_string(),
        }
    }

    fn edit(&mut self, sel: Selection, delta: i32) {
        if delta == 0 {
            return;
        }
        let sensitivity = self.sensitivity.get();
        let step = delta.signum();
        match sel {
            Selection::Input => self.step_input(step),
            Selection::PlaybackMode => {
                let cur = self.params.mode() as i32;
                let next = (cur + step).rem_euclid(mode_names(self.params.firmware.load(Ordering::Relaxed)).len() as i32);
                self.params.playback_mode.store(next as u32, Ordering::Relaxed);
            }
            Selection::Firmware => {
                let cur = self.params.firmware.load(Ordering::Relaxed) as i32;
                self.params.firmware.store((cur + step).rem_euclid(FIRMWARE_NAMES.len() as i32) as u32, Ordering::Relaxed);
            }
            Selection::Reverse => {
                if self.params.firmware.load(Ordering::Relaxed) == 1 {
                    self.params.reverse.store(delta > 0, Ordering::Relaxed);
                }
            }
            Selection::Position => bump(&self.params.position, delta, sensitivity, 0.0, 1.0),
            Selection::Size => bump(&self.params.size, delta, sensitivity, 0.0, 1.0),
            Selection::Pitch => bump(&self.params.pitch, delta, sensitivity, -48.0, 48.0),
            Selection::Density => bump(&self.params.density, delta, sensitivity, 0.0, 1.0),
            Selection::Texture => bump(&self.params.texture, delta, sensitivity, 0.0, 1.0),
            Selection::DryWet => bump(&self.params.dry_wet, delta, sensitivity, 0.0, 1.0),
            Selection::Spread => bump(&self.params.stereo_spread, delta, sensitivity, 0.0, 1.0),
            Selection::Feedback => bump(&self.params.feedback, delta, sensitivity, 0.0, 1.0),
            Selection::Reverb => bump(&self.params.reverb, delta, sensitivity, 0.0, 1.0),
            Selection::Freeze => self.params.freeze.store(delta > 0, Ordering::Relaxed),
            Selection::Trigger => {} // action only fires on press -- see reset()
        }
    }

    fn reset(&mut self, sel: Selection) {
        match sel {
            Selection::Input => self.select_input(None),
            Selection::Position => self.params.position.set(0.5),
            Selection::Size => self.params.size.set(0.5),
            Selection::Pitch => self.params.pitch.set(0.0),
            Selection::Density => self.params.density.set(DEFAULT_DENSITY),
            Selection::Texture => self.params.texture.set(0.5),
            Selection::DryWet => self.params.dry_wet.set(1.0),
            Selection::Spread => self.params.stereo_spread.set(0.0),
            Selection::Feedback => self.params.feedback.set(0.0),
            Selection::Reverb => self.params.reverb.set(0.0),
            Selection::Freeze => self.params.freeze.store(false, Ordering::Relaxed),
            Selection::Trigger => self.params.trigger.store(true, Ordering::Relaxed),
            Selection::PlaybackMode => {} // no sensible single default
            Selection::Firmware => self.params.firmware.store(0, Ordering::Relaxed),
            Selection::Reverse => self.params.reverse.store(false, Ordering::Relaxed),
        }
    }
}

#[allow(dead_code)] // not used by the main binary
impl CloudsApp {
    /// Real, windowed `(name, value, is_group)` rows -- mirrors this
    /// app's own `draw()` row-building, exposed for an alternate
    /// renderer (a live Slint screen) instead of drawn.
    pub(crate) fn display_rows(&self) -> Vec<(String, String, bool)> {
        self.visible_rows()
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", group_name(*g)), self.group_summary(*g), true)
                }
                Row::Leaf(sel) => (self.leaf_name(*sel), self.leaf_value(*sel), false),
                Row::Stop => ("Stop Sound".to_string(), "Press".to_string(), false),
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

    /// The real granular output monitor -- same `Params.
    /// monitor_history` `draw()`'s own scrolling-waveform panel
    /// reads, resampled to `n` points and converted to connected
    /// line-segment geometry (see `crate::app::polyline_segments`)
    /// instead of drawn directly.
    pub(crate) fn output_visual(&self, n: usize) -> crate::app::CloudsExtra {
        let mode = self.params.mode();
        let history = self.params.monitor_history.lock().unwrap();
        let raw: Vec<f32> = history.iter().copied().collect();
        drop(history);
        let waveform = if raw.len() >= 2 {
            let step = (raw.len() as f32 / n as f32).max(1.0);
            let resampled: Vec<f32> = (0..n).map(|i| raw[((i as f32 * step) as usize).min(raw.len() - 1)]).collect();
            let (mid_x, mid_y, length, angle_deg) = crate::app::polyline_segments(&resampled, 260.0, 190.0, true);
            crate::app::CurveSegments { mid_x, mid_y, length, angle_deg }
        } else {
            crate::app::CurveSegments::default()
        };
        crate::app::CloudsExtra {
            playback_mode: mode,
            playback_mode_name: mode_names(self.params.firmware.load(Ordering::Relaxed))[mode].to_string(),
            frozen: self.params.freeze.load(Ordering::Relaxed),
            waveform,
        }
    }
}

impl CloudsApp {
    fn knob(&self, i: usize) -> Knob<'_> {
        let p = &self.params;
        match CONTROLS[i % CONTROLS.len()].0 {
            Selection::Position => Knob::F(&p.position, 0.0, 1.0),
            Selection::Size => Knob::F(&p.size, 0.0, 1.0),
            Selection::Density => Knob::F(&p.density, 0.0, 1.0),
            Selection::Texture => Knob::F(&p.texture, 0.0, 1.0),
            Selection::Pitch => Knob::F(&p.pitch, -PITCH_RANGE, PITCH_RANGE),
            Selection::DryWet => Knob::F(&p.dry_wet, 0.0, 1.0),
            Selection::Feedback => Knob::F(&p.feedback, 0.0, 1.0),
            Selection::Reverb => Knob::F(&p.reverb, 0.0, 1.0),
            Selection::Spread => Knob::F(&p.stereo_spread, 0.0, 1.0),
            Selection::Freeze => Knob::B(&p.freeze),
            Selection::PlaybackMode => Knob::U(&p.playback_mode, mode_names(p.firmware.load(Ordering::Relaxed)).len() as u32),
            Selection::Firmware => Knob::U(&p.firmware, FIRMWARE_NAMES.len() as u32),
            Selection::Reverse => Knob::B(&p.reverse),
            // Trigger is an action (fired by knob 2's press, as in the
            // menu), InputLevel is never on the play view.
            Selection::Trigger | Selection::Input => Knob::None,
        }
    }
}

impl PlayHost for CloudsApp {
    fn kit_control_count(&self) -> usize {
        CONTROLS.len()
    }
    fn kit_label(&self, i: usize) -> String {
        CONTROLS[i % CONTROLS.len()].1.to_string()
    }
    fn kit_value(&self, i: usize) -> String {
        self.leaf_value(CONTROLS[i % CONTROLS.len()].0)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        self.knob(i).norm()
    }
    fn kit_stepped(&self, i: usize) -> bool {
        self.knob(i).stepped()
    }
    fn kit_steps(&self, i: usize) -> usize {
        match CONTROLS[i % CONTROLS.len()].0 {
            Selection::Firmware => FIRMWARE_NAMES.len(),
            Selection::PlaybackMode => mode_names(self.params.firmware.load(Ordering::Relaxed)).len(),
            _ => 0,
        }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.edit(CONTROLS[i % CONTROLS.len()].0, delta);
    }
    fn kit_reset(&mut self, i: usize) {
        self.reset(CONTROLS[i % CONTROLS.len()].0);
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        self.knob(i).set(v);
    }
    fn kit_line(&self) -> String {
        let frozen = if self.params.freeze.load(Ordering::Relaxed) { "  FROZEN" } else { "" };
        format!("{}{frozen}", self.leaf_value(Selection::PlaybackMode))
    }
}

impl App for CloudsApp {
    /// What audio input `port` listens to now (`None`: no such port; `Some(None)`: nothing).
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| self.input_choice())
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 { return false; }
        self.select_input(source);
        true
    }
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(
            self.controller_entries()
                .into_iter()
                .map(|(g, sel)| {
                    let group: String = group_name(g).to_string();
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

    fn play_surface(&self) -> bool {
        true
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        crate::app::play_kit::settings_of(self)
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::setting_shapes_of(self)
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        crate::app::play_kit::params_of(self)
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        // The firmware first: the saved Mode position is a fraction of that firmware's mode list.
        if let Some(fw) = saved.iter().find(|p| p.label == "Firmware").and_then(|p| p.norm).filter(|v| v.is_finite()) {
            self.params.firmware.store((fw.clamp(0.0, 1.0) * (FIRMWARE_NAMES.len() - 1) as f32).round() as u32, Ordering::Relaxed);
        }
        crate::app::play_kit::restore_in(self, saved)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        crate::app::play_kit::adjust_in(self, index, delta)
    }
    fn play_column(&self) -> Option<crate::app::PlayColumn> {
        (!self.kit.menu).then(|| self.kit.column(self))
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }
    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.kit.led_overlay(self)
    }
    fn needs_background_audio(&self) -> bool { self.params.input_levels.iter().any(|v| v.get() > 0.0) || self.params.ext_input_level.iter().any(|v| v.get() > 0.0) || self.params.freeze.load(Ordering::Relaxed) }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of(self, &self.slint_rows())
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
        if let Some(col) = self.play_column() {
            let mode = self.params.mode();
            let raw: Vec<f32> = self.params.monitor_history.lock().unwrap().iter().copied().collect();
            let trace = crate::app::resample_trace(&raw, 240);
            let (level, level_text) = crate::app::trace_level(&trace);
            let frozen = self.params.freeze.load(Ordering::Relaxed);
            // The module's four mode lights: one lit, breathing lime to orange (engine_leds.rs).
            let (mode_leds, mode_lit) = super::engine_leds::clouds_leds(mode as usize, super::engine_leds::clock_ms());
            return crate::app::SlintExtra::Rove(crate::app::RoveExtra {
                graph: 7,
                leds: mode_leds,
                led_active: mode_lit,
                action: "PRESETS".into(),
                // The engine's own grains: where they read, how long, which side, how far through.
                grains: {
                    let v = self.params.grain_view.lock().unwrap();
                    v.1[..v.0].iter().map(|g| [g.position, 1.0 - g.pan, (g.length * 8.0).clamp(0.05, 1.0), 1.0 - (g.age * 2.0 - 1.0).abs()]).collect()
                },
                curve: Vec::new(),
                curve_hi: [-1.0, -1.0],
                extras: Vec::new(),
                kicker: "GRANULAR PROCESSOR".into(),
                title: mode_names(self.params.firmware.load(Ordering::Relaxed))[mode].to_string(),
                layer: col.layer,
                trace,
                tag_left: format!("{} GRAINS", self.params.grain_view.lock().unwrap().0),
                tag_right: if frozen { "FROZEN" } else { "LIVE" }.into(),
                dials: col.dials,
                footer: if frozen { "FREEZE ON".into() } else { String::new() },
                level,
                level_text,
            ..Default::default()
        });
        }
        // The R1 menu is for functionality only: no visualiser beside it.
        crate::app::SlintExtra::None
    }

    fn tick(&mut self, input: &Input) {
        // The play view takes the knobs and D-pad first; in the menu they
        // pass straight through.
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        let input = &step.input;
        let rows = self.visible_rows();
        self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
        let current = rows.get(self.list.selected).copied();

        if input.knob1_press {
            if let Some(Row::Group(g)) = current {
                self.expanded[g] = true; // menus scroll, they don't collapse
            }
        }
        if matches!(current, Some(Row::Stop)) && (input.knob2_press || input.knob2 != 0) {
            crate::app::request_stop();
        }
        if let Some(Row::Leaf(sel)) = current {
            self.edit(sel, input.knob2);
            if input.knob2_press {
                self.reset(sel);
            }
        }
        // No grid usage of its own -- Clouds processes whatever audio is
        // routed in; its pads are the kit's Throws/Controls/Moments.
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(CloudsProcessor {
            params: Arc::clone(&self.params),
            audio_bus: Arc::clone(&self.audio_bus),
            granulator: Granulator::new(),
            input_mono: Vec::new(),
            output_mono: Vec::new(),
            jacks: self.params.jacks.clone(),
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(CLOUDS_BG))
            .draw(fb)
            .ok();

        let title = MonoTextStyle::new(&SPLEEN_16X32, CLOUDS_TITLE);
        Text::new("Clouds", Point::new(16, 30), title).draw(fb).ok();

        let accent = MonoTextStyle::new(&SPLEEN_6X12, CLOUDS_ACCENT);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, CLOUDS_DIM);

        let rows = self.visible_rows();
        let display_rows: Vec<(String, String)> = rows
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", group_name(*g)), self.group_summary(*g))
                }
                Row::Leaf(sel) => (format!("    {}", self.leaf_name(*sel)), self.leaf_value(*sel)),
                Row::Stop => ("    Stop Sound".to_string(), "Press".to_string()),
            })
            .collect();
        if self.kit.menu {
            self.list.draw_themed(fb, 16, 44, 24, 10, &display_rows, CLOUDS_BG, CLOUDS_DIM, CLOUDS_ACCENT);
        } else if let Some(col) = self.play_column() {
            // Kept left of the output monitor at x = 400.
            let pal = kit::draw::Palette { bg: CLOUDS_BG, ink: CLOUDS_TITLE, accent: CLOUDS_ACCENT, dim: CLOUDS_DIM, faint: CLOUDS_MIDLINE };
            kit::draw::column(fb, &col, 16, 40, 370, 280, pal);
        }

        // --- Right: live output monitor, same scrolling-waveform
        // technique as Plaits'/Pam's/Anemone's panels. ---
        let panel_x = 400;
        let panel_y = 44;
        let panel_w = 220;
        let panel_h = 250;
        let frozen = self.params.freeze.load(Ordering::Relaxed);
        let label = if frozen { "Output (frozen)" } else { "Output" };
        Text::new(label, Point::new(panel_x, panel_y - 4), accent).draw(fb).ok();

        let mid_y = panel_y + panel_h / 2;
        Line::new(Point::new(panel_x, mid_y), Point::new(panel_x + panel_w, mid_y))
            .into_styled(PrimitiveStyle::with_stroke(CLOUDS_MIDLINE, 1))
            .draw(fb)
            .ok();

        let history = self.params.monitor_history.lock().unwrap();
        if history.len() >= 2 {
            let step = panel_w as f32 / (history.len() - 1) as f32;
            let color = if frozen { CLOUDS_FROZEN } else { CLOUDS_ACCENT };
            let style = PrimitiveStyle::with_stroke(color, 1);
            for i in 0..history.len() - 1 {
                let v0 = history[i].clamp(-1.0, 1.0);
                let v1 = history[i + 1].clamp(-1.0, 1.0);
                let p0 = Point::new(panel_x + (i as f32 * step) as i32, mid_y - (v0 * panel_h as f32 / 2.0) as i32);
                let p1 =
                    Point::new(panel_x + ((i + 1) as f32 * step) as i32, mid_y - (v1 * panel_h as f32 / 2.0) as i32);
                Line::new(p0, p1).into_styled(style).draw(fb).ok();
            }
        }
        drop(history);

        let hint = match rows.get(self.list.selected) {
            _ if !self.kit.menu => "◀▶ POSITION/SIZE · ▲▼ MODE · R1 MENU (INPUTS)".to_string(),
            Some(Row::Group(_)) => "up/down: browse   SELECT: expand/collapse".to_string(),
            Some(Row::Stop) => "SELECT or left/right: stop this app's sound".to_string(),
            Some(Row::Leaf(sel)) => format!("left/right: change {}   hold SELECT: reset", self.leaf_name(*sel)),
            None => String::new(),
        };
        Text::new(&hint, Point::new(16, 337), dim).draw(fb).ok();
    }
}

struct CloudsProcessor {
    params: Arc<Params>,
    audio_bus: Arc<AudioBus>,
    granulator: Granulator,
    input_mono: Vec<f32>,
    output_mono: Vec<f32>,
    jacks: crate::modbus::ModuleJacks,
}

impl AudioProcessor for CloudsProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let frames = buffer.len() / channels;
        self.input_mono.clear();
        self.input_mono.resize(frames, 0.0);

        // Input mixer: sum every routed source at its own level --
        // each level additionally modulatable via modbus.rs, on top of
        // the knob value, same additive pattern as everywhere else.
        let num_inputs = self.audio_bus.len().min(self.params.input_levels.len());
        for i in 0..num_inputs {
            let level = (self.params.input_levels[i].get() + self.params.ext_input_level[i].get()).clamp(0.0, 2.0);
            if level <= 0.0 {
                continue;
            }
            if let Some(src) = self.audio_bus.get(i) {
                let src = src.lock().unwrap();
                for (m, s) in self.input_mono.iter_mut().zip(src.iter()) {
                    *m += *s * level;
                }
            }
        }

        let params = CloudsParams {
            firmware: self.params.firmware.load(Ordering::Relaxed) as usize,
            reverse: self.params.reverse.load(Ordering::Relaxed),
            playback_mode: self.params.mode() as i32,
            position: (self.params.position.get() + self.params.ext_position.get()).clamp(0.0, 1.0),
            size: (self.params.size.get() + self.params.ext_size.get()).clamp(0.0, 1.0),
            pitch: (self.params.pitch.get() + self.params.ext_pitch.get()).clamp(-48.0, 48.0),
            density: (self.params.density.get() + self.params.ext_density.get()).clamp(0.0, 1.0),
            texture: (self.params.texture.get() + self.params.ext_texture.get()).clamp(0.0, 1.0),
            dry_wet: (self.params.dry_wet.get() + self.params.ext_dry_wet.get()).clamp(0.0, 1.0),
            stereo_spread: self.params.stereo_spread.get().clamp(0.0, 1.0),
            feedback: (self.params.feedback.get() + self.params.ext_feedback.get()).clamp(0.0, 1.0),
            reverb: (self.params.reverb.get() + self.params.ext_reverb.get()).clamp(0.0, 1.0),
            freeze: self.params.freeze.load(Ordering::Relaxed) || self.params.ext_freeze.get() > 0.5,
            trigger: self.params.trigger.swap(false, Ordering::Relaxed) | self.jacks.poll_trig(),
        };

        self.output_mono.clear();
        self.output_mono.resize(frames, 0.0);
        self.granulator.render(&self.input_mono, &mut self.output_mono, sample_rate, &params);
        if let Ok(mut v) = self.params.grain_view.try_lock() {
            let n = self.granulator.grains(&mut v.1);
            v.0 = n;
        }

        {
            let mut hist = self.params.monitor_history.lock().unwrap();
            for s in &self.output_mono {
                hist.push_back(*s);
                if hist.len() > MONITOR_LEN {
                    hist.pop_front();
                }
            }
        }

        {
            let mut bus_out = self.params.bus_out.lock().unwrap();
            bus_out.clear();
            bus_out.extend_from_slice(&self.output_mono);
        }

        // The Mixer app's channel fader for this app -- applied only
        // to what reaches the device, not to `bus_out` above (see
        // plaits.rs for the same pattern).
        let mix_level = (self.params.mix_level.get() + self.params.ext_mix_level.get()).clamp(0.0, 2.0);
        for (frame, sample) in buffer.chunks_mut(channels).zip(self.output_mono.iter()) {
            for out in frame.iter_mut() {
                *out = *sample * mix_level;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// More than the old `MAX_INPUTS` (8) real apps registered into
    /// `AudioBus` -- every one of them must still show up in this
    /// app's own input list, not just the first 8. This is exactly
    /// the bug that made Tape and Voltage (alphabetically the last
    /// two of the 11 real apps that register) invisible as inputs
    /// here, even though `AudioBus` itself already tracked them fine.
    #[test]
    fn the_input_row_selects_one_source_and_reaches_the_last_of_many() {
        let audio_bus = Arc::new(AudioBus::new());
        for i in 0..160 {
            audio_bus.register(format!("source-{i}"));
        }
        let app = CloudsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(6.0)), Arc::new(ModBus::new()), audio_bus, Arc::new(MixerBus::new()));
        assert_eq!(app.group_leaves(0).len(), 1, "one Input row, not a mixer");
        assert_eq!(app.input_choice(), None);
        app.step_input(1);
        assert_eq!(app.input_choice(), Some(0));
        app.step_input(-2);
        assert_eq!(app.input_choice(), Some(160), "wraps round to the last of 161 sources");
        assert_eq!((0..161).filter(|&i| app.params.input_levels[i].get() > 0.0).count(), 1, "exactly one source is on");
    }

    fn new_app() -> CloudsApp {
        CloudsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(6.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
    }

    #[test]
    fn opens_playable_knob1_moves_position_and_r1_opens_the_menu() {
        let mut app = new_app();
        assert!(app.play_column().is_some(), "play view first");
        let pos = app.params.position.get();
        app.tick(&Input { knob1: 3, ..Default::default() });
        assert!(app.params.position.get() > pos, "knob 1 is Position on the play view");
        app.tick(&Input { navigation_steps: -1, ..Default::default() });
        assert_eq!(app.params.playback_mode.load(Ordering::Relaxed), 1, "D-pad up = next playback mode (Stretch)");
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.play_column().is_none(), "R1 opens the full menu");
    }

    #[test]
    fn throws_freeze_and_shift_an_octave_then_spring_back() {
        let mut app = new_app();
        let hold = |rank: usize| Input { grid: std::array::from_fn(|i| i == kit::rank_pad(rank)), ..Default::default() };
        app.tick(&hold(0));
        assert!(app.params.freeze.load(Ordering::Relaxed), "FREEZE held");
        app.tick(&Input::default());
        assert!(!app.params.freeze.load(Ordering::Relaxed), "and released");
        app.tick(&hold(1));
        assert!((app.params.pitch.get() - 12.0).abs() < 1e-3, "OCT UP = +12 st, got {}", app.params.pitch.get());
        app.tick(&Input::default());
        assert!(app.params.pitch.get().abs() < 1e-4, "back to the knob's pitch");
    }

    #[test]
    fn the_trig_jack_changes_what_the_granulator_does() {
        let run = |trig: bool| {
            let modbus = Arc::new(ModBus::new());
            let bus = Arc::new(AudioBus::new());
            let src = bus.register("Src");
            let mut app = CloudsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(6.0)), Arc::clone(&modbus), Arc::clone(&bus), Arc::new(MixerBus::new()));
            app.params.dry_wet.set(1.0);
            app.params.density.set(0.5);
            app.params.input_levels[0].set(1.0);
            let mut p = app.audio_processor().unwrap();
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 1024];
            for i in 0..200 {
                *src.lock().unwrap() = (0..512).map(|n| ((n + i * 512) as f32 * 0.07).sin() * 0.5).collect();
                if trig {
                    modbus.cv_write("Clouds: Trig", if i % 20 < 2 { 1.0 } else { 0.0 });
                }
                p.process(&mut buf, 2, 48_000.0);
                out.extend(buf.iter().copied());
            }
            out.iter().map(|v| v * v).sum::<f32>() / out.len() as f32
        };
        let (quiet, struck) = (run(false), run(true));
        assert!(struck > quiet * 1.5 + 1e-9, "trig edges fire grains: {quiet} vs {struck}");
    }

    // --- Firmware: Stock / Parasite -------------------------------------------------------------------

    fn firmware_row(app: &CloudsApp) -> Option<(String, crate::app::RowShape)> {
        let rows = app.slint_rows();
        let shapes = app.slint_row_shapes();
        rows.iter().position(|(l, _, g)| !g && l == "Firmware").map(|i| (rows[i].1.clone(), shapes[i]))
    }

    #[test]
    fn the_firmware_row_lists_stock_and_parasite_and_is_saved_with_the_patch() {
        let mut app = new_app();
        assert_eq!(firmware_row(&app), Some(("Stock".to_string(), crate::app::RowShape::Choice(0, 3))), "a Firmware row in the menu");
        app.edit(Selection::Firmware, 1);
        assert_eq!(firmware_row(&app), Some(("Parasite".to_string(), crate::app::RowShape::Choice(1, 3))));
        app.edit(Selection::PlaybackMode, -1); // from Granular back round to the last mode
        assert_eq!(app.leaf_value(Selection::PlaybackMode), "Resonestor");
        let saved = app.instance_params();
        assert!(saved.iter().any(|p| p.label == "Firmware" && p.norm == Some(0.5)), "the firmware is a saved parameter");
        let mut copy = new_app();
        copy.restore_params(&saved);
        assert_eq!(copy.leaf_value(Selection::Firmware), "Parasite");
        assert_eq!(copy.leaf_value(Selection::PlaybackMode), "Resonestor", "the mode comes back as the Parasite's mode, not a stock one");
        // And through the adjust_setting path the launcher/node view use.
        let mut third = new_app();
        let idx = third.instrument_settings().iter().position(|s| s.label == "Firmware").unwrap();
        third.adjust_setting(idx, 1);
        assert_eq!(third.leaf_value(Selection::Firmware), "Parasite");
        assert_eq!(third.instrument_settings()[idx].value, "Parasite", "the launcher detail panel and node view read this");
    }

    #[test]
    fn oliverb_and_resonestor_exist_only_on_the_parasite() {
        let mut app = new_app();
        for _ in 0..4 { app.edit(Selection::PlaybackMode, 1); }
        assert_eq!(app.params.mode(), 0, "stock Clouds has four modes and wraps");
        app.edit(Selection::Firmware, 1);
        for _ in 0..4 { app.edit(Selection::PlaybackMode, 1); }
        assert_eq!(app.leaf_value(Selection::PlaybackMode), "Oliverb");
        app.edit(Selection::PlaybackMode, 1);
        assert_eq!(app.leaf_value(Selection::PlaybackMode), "Resonestor");
        // Back to stock with a Parasite-only mode chosen: the mode reads as the last stock one, never out of range.
        app.edit(Selection::Firmware, -1);
        assert!(app.params.mode() < 4);
    }

    /// A processor fed a steady tone on bus input 0, plus the app to drive it.
    fn tone_rig(setup: impl FnOnce(&mut CloudsApp)) -> (CloudsApp, Box<dyn AudioProcessor>, Arc<Mutex<Vec<f32>>>) {
        let bus = Arc::new(AudioBus::new());
        let src = bus.register("Src");
        let mut app = CloudsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(6.0)), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()));
        app.params.input_levels[0].set(1.0);
        app.params.dry_wet.set(1.0);
        // Below 0.5 Density seeds grains on a steady clock (above it, by chance): the test hears grains every time.
        app.params.density.set(0.3);
        setup(&mut app);
        let p = app.audio_processor().unwrap();
        (app, p, src)
    }

    fn feed(src: &Arc<Mutex<Vec<f32>>>, block: usize) {
        *src.lock().unwrap() = (0..512).map(|n| ((n + block * 512) as f32 * 0.09).sin() * 0.4).collect();
    }

    fn run_blocks(p: &mut Box<dyn AudioProcessor>, src: &Arc<Mutex<Vec<f32>>>, from: usize, n: usize, out: &mut Vec<f32>) {
        let mut buf = vec![0.0f32; 1024];
        for b in from..from + n {
            feed(src, b);
            p.process(&mut buf, 2, 48_000.0);
            out.extend(buf.chunks(2).map(|f| f[0]));
        }
    }

    fn energy(v: &[f32]) -> f32 {
        v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32
    }

    #[test]
    fn kammerl_runs_its_own_engine_and_has_a_beat_repeat() {
        let play = |fw: u32, mode: u32| {
            let (_app, mut p, src) = tone_rig(|a| {
                a.params.firmware.store(fw, Ordering::Relaxed);
                a.params.playback_mode.store(mode, Ordering::Relaxed);
                a.params.trigger.store(true, Ordering::Relaxed);
            });
            let mut out = Vec::new();
            run_blocks(&mut p, &src, 0, 120, &mut out);
            out
        };
        let kam = play(2, 0);
        assert!(energy(&kam[20_000..]) > 1e-5, "Kammerl's granular sounds ({})", energy(&kam[20_000..]));
        let beat = play(2, 4);
        assert!(beat.iter().all(|v| v.is_finite()), "beat repeat is finite");
        assert!(energy(&beat[20_000..]) > 1e-6, "beat repeat sounds ({})", energy(&beat[20_000..]));
        let diff: f32 = beat.iter().zip(&kam).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / beat.len() as f32;
        assert!(diff > 1e-6, "beat repeat is not the granular mode (diff energy {diff})");
        let spectral = play(2, 3);
        assert!(spectral.iter().all(|v| v.is_finite()) && energy(&spectral[20_000..]) > 1e-7, "spectral cloud sounds");
    }

    #[test]
    fn beat_repeat_and_spectral_cloud_exist_only_on_kammerl() {
        let mut app = new_app();
        app.edit(Selection::Firmware, -1); // wraps to the last firmware
        assert_eq!(app.leaf_value(Selection::Firmware), "Kammerl");
        for _ in 0..4 { app.edit(Selection::PlaybackMode, 1); }
        assert_eq!(app.leaf_value(Selection::PlaybackMode), "Beat Repeat");
        app.edit(Selection::PlaybackMode, 1);
        assert_eq!(app.leaf_value(Selection::PlaybackMode), "Granular", "five modes, then wraps");
    }

    #[test]
    fn the_parasite_runs_its_own_engine_not_the_stock_one() {
        let play = |fw: u32, mode: u32| {
            let (_app, mut p, src) = tone_rig(|a| {
                a.params.firmware.store(fw, Ordering::Relaxed);
                a.params.playback_mode.store(mode, Ordering::Relaxed);
            });
            let mut out = Vec::new();
            run_blocks(&mut p, &src, 0, 120, &mut out);
            out
        };
        let (stock, para) = (play(0, 0), play(1, 0));
        let diff: f32 = stock.iter().zip(&para).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / stock.len() as f32;
        assert!(energy(&para[20_000..]) > 1e-5 && energy(&stock[20_000..]) > 1e-5, "both sound: parasite {} stock {}", energy(&para[20_000..]), energy(&stock[20_000..]));
        assert!(diff > 1e-5, "the Parasite's granular differs from stock's (diff energy {diff})");
        // Resonestor is the Parasite's: a tuned resonator that rings with energy, where stock mode 3 is Spectral.
        let reso = play(1, 5);
        assert!(energy(&reso[20_000..]) > 1e-5, "Resonestor sounds");
        let oliverb = play(1, 4);
        assert!(energy(&oliverb[20_000..]) > 1e-5, "Oliverb sounds");
        assert!(reso.iter().chain(oliverb.iter()).all(|v| v.is_finite()));
    }

    #[test]
    fn switching_firmware_crossfades_without_a_click_in_either_direction() {
        let max_step = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        let (_steady_app, mut p, src) = tone_rig(|_| {});
        let mut steady = Vec::new();
        run_blocks(&mut p, &src, 0, 60, &mut steady);
        let base = max_step(&steady[10_000..]);
        // Drive the switch through the same shared params the menu edits.
        let (app, mut p, src) = tone_rig(|_| {});
        let mut out = Vec::new();
        run_blocks(&mut p, &src, 0, 40, &mut out);
        let before = out.len();
        for (i, fw) in [1u32, 0, 1].into_iter().enumerate() {
            app.params.firmware.store(fw, Ordering::Relaxed);
            run_blocks(&mut p, &src, 40 + i * 20, 20, &mut out);
        }
        let around = max_step(&out[before.saturating_sub(64)..]);
        assert!(out.iter().all(|v| v.is_finite()));
        assert!(around <= base * 1.5 + 0.05, "no click across three switches: biggest step {around} vs steady {base}");
    }

    #[test]
    fn switching_firmware_on_the_audio_thread_allocates_nothing() {
        use crate::apps::studio::tests::alloc_guard;
        let (app, mut p, src) = tone_rig(|_| {});
        let mut buf = vec![0.0f32; 1024];
        let mut block = |p: &mut Box<dyn AudioProcessor>, i: usize| {
            feed(&src, i);
            alloc_guard::count(|| p.process(&mut buf, 2, 48_000.0)).1
        };
        for i in 0..6 { block(&mut p, i); } // warm-up sizes the scratch
        let mut calls = 0;
        for i in 0..40 {
            if i % 8 == 0 { app.params.firmware.store((i as u32 / 8) % 2, Ordering::Relaxed); }
            calls += block(&mut p, 6 + i);
        }
        assert_eq!(calls, 0, "a firmware switch builds nothing: both engines were made with the processor");
    }

    #[test]
    fn trigger_on_the_controls_layer_fires_one_grain() {
        let mut app = new_app();
        app.toggle_grid_mode(); // Controls
        let trigger = kit::rank_pad(11);
        app.tick(&Input { grid: std::array::from_fn(|i| i == trigger), ..Default::default() });
        app.tick(&Input { knob2_press: true, ..Default::default() });
        assert!(app.params.trigger.load(Ordering::Relaxed), "knob 2's press on the grabbed Trigger pad fires it, as in the menu");
    }

    /// A fresh Clouds, fed audio and left at its defaults, must make sound: the default Density used to sit in the
    /// firmware's zero-overlap dead zone.
    #[test]
    fn a_fresh_clouds_fed_audio_makes_sound_at_its_defaults() {
        assert!(!(0.47..=0.53).contains(&DEFAULT_DENSITY), "the default Density is in the dead zone");
        let bus = Arc::new(AudioBus::new());
        let src = bus.register("Src");
        let mut app = CloudsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(6.0)), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()));
        assert_eq!(app.params.density.get(), DEFAULT_DENSITY);
        app.select_input(Some(0));
        app.params.dry_wet.set(1.0); // wet only: nothing of the dry input can leak into the result
        let mut p = app.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 1024];
        let mut peak = 0.0f32;
        for b in 0..400 {
            *src.lock().unwrap() = (0..512).map(|n| ((n + b * 512) as f32 * 0.09).sin() * 0.4).collect();
            p.process(&mut buf, 2, 48_000.0);
            if b > 200 { peak = buf.iter().fold(peak, |m, s| m.max(s.abs())); }
        }
        assert!(peak > 0.01, "Clouds is silent at its defaults ({peak})");
        app.reset(Selection::Density);
        assert_eq!(app.params.density.get(), DEFAULT_DENSITY);
    }
}

/// Builds the app from the shared services (see `AppContext` and
/// registry.rs) -- the one entry point the app registry needs, so this
/// file can be dropped in or removed without editing anything else.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(CloudsApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
#[path = "clouds_preset_tests.rs"]
mod preset_tests;
