//! The real, unified device -- not one isolated app in its own
//! process, but the same `Registry`/manifest-driven app list, shared
//! `ModBus`/`AudioBus`/`MixerBus`/audio engine, and F1(Home)/F4(Mixer)
//! navigation `main.rs`/`os.rs`/`registry.rs` use for the real
//! embedded_graphics firmware -- just rendered through Slint instead.
//! Manifests register dormant app factories. Engines are constructed on first
//! use; transports, live routes, visible screens and tails determine activity.
//!
//! This is the actual assembly the individual `slint_*_live.rs`
//! examples were scoping work for -- each of those proved one app's
//! screen could drive real logic/audio in isolation; this wires all
//! of them together into the one device those screens were always
//! meant to live inside. Every app currently renders through the same
//! generic `ParamListColumn` (real windowed rows, real knob nav/edit/
//! press, real pad triggering, Mixer's real fader bars) rather than
//! each app's own bespoke visualizer (Plaits' engine dots/analyzer,
//! Sequencer's step grid, Cascade's operator graph, ...) -- those are
//! still real per-app screens in their own `slint_*_live.rs` file;
//! folding each one's bespoke visual into this shared shell is the
//! next pass, once this connected shell itself is right.
//!
//! Run it:
//!     cargo run --example slint_home_live
//!
//! Controls: left knob scrolls the home list (or the active app's real
//! menu); knob press selects/expands; right knob edits a leaf's value;
//! pads trigger/hold whatever the active app reads them as (a note,
//! a step toggle, ...); F1 returns to the home list; F3
//! starts/stops the active app's transport, if it has one; F4 jumps
//! straight to the Mixer from anywhere. A real MIDI controller (if
//! one's plugged in) drives the same controls alongside the mouse --
//! see live_midi.rs.

#[path = "../src/app.rs"]
mod app;
#[path = "../src/arpeggiator.rs"]
mod arpeggiator;
#[path = "../src/audio.rs"]
mod audio;
#[path = "../src/clock.rs"]
#[allow(dead_code)]
mod clock;
#[path = "../src/audio_bus.rs"]
mod audio_bus;
#[path = "../src/audio_devices.rs"]
mod audio_devices;
#[path = "../src/clouds_ffi.rs"]
mod clouds_ffi;
#[path = "../src/controller.rs"]
mod controller;
#[path = "../src/controller_map.rs"]
mod controller_map;
#[path = "../src/gamepad_gilrs.rs"]
mod gamepad_gilrs;
#[path = "../src/display.rs"]
mod display;
// Same real GameController.framework-based gamepad support the main
// binary has (see gamepad.rs's own doc comment for why not `gilrs`) --
// this dev-preview tool has its own separate `main()`/window/
// ControllerState, so it needs its own copy of the spawn call too.
#[cfg(target_os = "macos")]
#[path = "../src/gamepad.rs"]
mod gamepad;
#[path = "../src/led_output.rs"]
mod led_output;
#[path = "../src/pad_lights.rs"]
mod pad_lights;
#[path = "../src/manifest.rs"]
mod manifest;
#[path = "../src/midi_map.rs"]
mod midi_map;
#[path = "../src/mixer_bus.rs"]
mod mixer_bus;
#[path = "../src/modbus.rs"]
mod modbus;
#[path = "../src/studio_link.rs"]
mod studio_link;
#[path = "../src/rig.rs"]
mod rig;
#[path = "../src/patch.rs"]
mod patch;
#[path = "../src/patch_map.rs"]
mod patch_map;
#[path = "../src/paramlist.rs"]
mod paramlist;
#[path = "../src/plaits_ffi.rs"]
mod plaits_ffi;
#[path = "../src/synthesis/mod.rs"]
mod synthesis;
#[path = "../src/registry.rs"]
mod registry;
#[path = "../src/spleen_fonts.rs"]
mod spleen_fonts;
#[path = "../src/startup_logo.rs"]
mod startup_logo;
#[path = "../src/theme.rs"]
mod theme;
#[path = "../src/util.rs"]
mod util;
#[path = "slint_common/live_midi.rs"]
mod live_midi;

// Every app, found by build.rs exactly as the device binary finds them
// (see src/apps/mod.rs) -- adding an app needs no edit here.
#[path = "../src/apps/mod.rs"]
mod apps;
#[path = "../src/note_bus.rs"]
mod note_bus;
#[path = "../src/midi_devices.rs"]
mod midi_devices;
#[path = "../src/io_cards.rs"]
mod io_cards;

/// Stand-in for the eventual STM32Cube.AI inference call -- same no-op
/// `main.rs` defines at its own crate root.
pub fn run_inference(block: &mut [f32]) {
    let _ = block;
}

use app::{App, Input};
use audio_bus::AudioBus;
use audio_devices::AudioHost;
use controller::ControllerState;
use mixer_bus::MixerBus;
use modbus::ModBus;
use paramlist::ParamList;
use registry::Registry;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use util::AtomicF32;

const APPS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/apps");
/// A dial's value, split into the number in the arc and the unit under the
/// name when the value states one ("0.2 Hz" -> "0.2", "Hz"). Only real units
/// are split off; "50%", "C3" and "random" stay whole.
fn split_unit(value: &str) -> (String, String) {
    const UNITS: [&str; 14] = ["kHz", "Hz", "ms", "s", "dB", "st", "oct", "BPM", "bpm", "V", "mV", "cents", "semi", "deg"];
    let v = value.trim();
    let digits = v.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',' || c == '-' || c == '+')).unwrap_or(v.len());
    if digits > 0 {
        let unit = v[digits..].trim();
        if UNITS.contains(&unit) { return (v[..digits].to_string(), unit.to_string()); }
    }
    (value.to_string(), String::new())
}

/// Five 44px rows leave room for scroll hints and dedicated panel toolbars.
/// The selected row stays in the app's existing window; no settings are dropped.
const VISIBLE_ROWS: usize = 5;
const WIDE_MENU_ROWS: usize = 5;
const HOME_VISIBLE_ROWS: usize = 6;
const HOME_TILES: usize = 8;

/// What a Home tile does. Every tile is a real destination: an installed app,
/// a system role, or the launcher list filtered to a section.
enum HomeTileAction {
    Play, List(usize), App(&'static str), Role(app::SystemRole) }

fn home_tile_action(tile: usize) -> HomeTileAction {
    match tile {
        0 => HomeTileAction::Play,                          // Play: rigs or apps
        1 => HomeTileAction::App("Keyboard"),
        2 => HomeTileAction::Role(app::SystemRole::Mixer),
        3 => HomeTileAction::App("Studio"),                 // Studio: the multitrack every app records into
        4 => HomeTileAction::App("Projects"),               // Projects: the SD card's projects folder
        5 => HomeTileAction::App("Files"),                  // Files: the SD card itself
        6 => HomeTileAction::List(launcher::CV_TOOLS),     // CV Tools: the CV section
        _ => HomeTileAction::Role(app::SystemRole::Settings),
    }
}

/// The info line under the grid for the focused tile.
fn home_tile_hint(tile: usize, installed: usize) -> String {
    match tile {
        0 => format!("PLAY \u{B7} RIGS, OR ANY OF {installed} APPS"),
        1 => "KEYBOARD \u{B7} PLAY ANY APP, ARP, CHORDS, SCALES".into(),
        2 => "MIXER \u{B7} LEVELS FOR EVERY INSTRUMENT".into(),
        3 => "STUDIO \u{B7} RECORD ANY APP INTO EIGHT TRACKS".into(),
        4 => "PROJECTS \u{B7} SD CARD / PROJECTS".into(),
        5 => "FILES \u{B7} THE SD CARD".into(),
        6 => "CV TOOLS \u{B7} CV OUT, ORNAMENTS & CRIMES".into(),
        _ => "SYSTEM \u{B7} AUDIO, CONTROLLERS, PREFERENCES".into(),
    }
}

// A window of an app's own, beside the device's (App::popout): its picture,
// with the keyboard forwarded to the app. O&C uses it, one per module.
slint::slint! {
    export component PopoutWindow inherits Window {
        in property <image> frame;
        in property <string> window-title;
        title: root.window-title;
        preferred-width: 640px;
        preferred-height: 360px;
        min-width: 320px;
        min-height: 180px;
        background: #05070b;
        callback key(string, bool);
        init => { fs.focus(); }
        fs := FocusScope {
            key-pressed(event) => { root.key(event.text, true); accept }
            key-released(event) => { root.key(event.text, false); accept }
            Image {
                source: root.frame;
                width: parent.width;
                height: parent.height;
                image-fit: contain;
                image-rendering: pixelated;
            }
        }
    }
}

slint::slint! {
    import { Rev2Panel } from "slint_common/rev2_panel.slint";
    import { ForgePanel } from "slint_common/forge_panel.slint";
    import { OraclePanel } from "slint_common/oracle_panel.slint";
    import { PulsarPanel } from "slint_common/pulsar_panel.slint";
    import { TinkertonePanel } from "slint_common/tinkertone_panel.slint";
    export { ShowcaseStyle } from "slint_common/showcase_style.slint";
    import { StudioPanel } from "slint_common/studio_panel.slint";
    import { ChopPanel } from "slint_common/chop_panel.slint";
    import { PlayColumn } from "slint_common/play_column.slint";
    import { ControllerPanel } from "slint_common/controller_panel.slint";
    import { VectorFilterPanel } from "slint_common/vector_filter_panel.slint";
    import { SettingsPanel } from "slint_common/settings_panel.slint";
    import { LauncherPanel } from "slint_common/launcher_panel.slint";
    import { HomeTiles } from "slint_common/home_tiles.slint";
    import { PlayHub, RigList, RigPanel, RigPicker, RigBox } from "slint_common/rig_panel.slint";
    import { MapPanel, MapBox, MapCable, MapRow } from "slint_common/map_panel.slint";
    import { RoveScreen } from "slint_common/rove_screen.slint";
    import { MixerBoard } from "slint_common/mixer_board.slint";
    import { RetroPanel } from "slint_common/retro_panel.slint";
    import { NornsPanel } from "slint_common/norns_panel.slint";
    import { AtlasPanel } from "slint_common/atlas_panel.slint";
    import { GridPanel } from "slint_common/grid_panel.slint";
    import { PortalPanel } from "slint_common/portal_panel.slint";
    import { ScalePanel } from "slint_common/scale_panel.slint";
    import { CollectionPanel } from "slint_common/collection_panel.slint";
    import { DeviceFrame, BarSegment, ParamListColumn } from "slint_common/device_frame.slint";

    import { InstrumentLabel, InstrumentHeading, ScopeSurface, SignalTrace, ValueTrack, InstrumentPanel, VectorSegment } from "slint_common/instrument_widgets.slint";

    import { BebotPanel } from "slint_common/bebot_panel.slint";
    import { BloomPanel } from "slint_common/bloom_panel.slint";

    export component LiveHomeScreen inherits DeviceFrame {
        // Boot sequence (SZYK -> ROVE, see startup_logo.rs): blanks the
        // title/breadcrumb/bottom bar entirely while a splash stage is
        // showing, same bare-screen look `os.rs`'s own `draw_splash`
        // has on the real device -- only the centered logo, nothing
        // else. See the full-screen overlay at the end of the body
        // below for the logo itself.
        in-out property <bool> splash-active: true;
        in-out property <bool> preview-render: false;
        in-out property <image> splash-image;
        in-out property <bool> splash-is-szyk: true;
        app-name: root.splash-active ? "" : (root.on-home ? (root.play-view == 1 ? "Play" : root.play-view == 2 ? "Rigs" : root.play-view >= 3 ? root.rig-name : "ROVE") : root.active-app-name);
        in property <bool> audio-connected: true;
        breadcrumb: root.splash-active ? "" : ((!root.audio-connected && !root.preview-render ? "AUDIO UNAVAILABLE / SETTINGS" : root.on-home ? "SELECT AN APP" : (root.midi-target-label != "" ? "PADS → " + root.midi-target-label : root.preview-render ? "OFFLINE / SOFTWARE RENDER" : root.audio-connected ? "LIVE -- REAL AUDIO" : "AUDIO UNAVAILABLE / SETTINGS")) + (root.cpu-visible ? "   CPU " + Math.round(root.cpu-load-pct) + "%" : ""));
        // F1 doubles as a shortcut to Settings while already on the
        // home screen (Home itself would be a no-op there); F3 only
        // shows Start/Stop when the active app actually has a
        // transport (`transport-label` is empty for one that
        // doesn't -- see `App::running`), instead of showing a
        // Start/Stop button on apps with nothing to start.
        bar: root.splash-active ? [
            { label: "", active: false },
            { label: "", active: false },
            { label: "", active: false },
            { label: "", active: false },
        ] : [
            { label: root.on-home ? (root.play-view > 0 ? "BACK" : root.home-tiles ? (root.has-settings ? "SETTINGS" : "—") : "BACK") : (root.in-rig ? "MAP" : "HOME"), active: false },
            {
                label: root.on-home ? (root.play-view == 1 ? "RIGS" : root.play-view == 2 ? "APPS" : root.play-view == 3 ? "SWAP" : root.play-view >= 4 ? "—" : root.home-tiles ? "APPS" : "CATEGORY") : root.grid-mode-label != "" ? "PADS: " + root.grid-mode-label : (root.midi-target-label != "" ? "DISARM" : root.pad-lock-available && !root.on-home ? "MIDI ARM" : "—"),
                active: root.grid-mode-label != "" ? root.grid-mode-label == "PAD" : root.midi-target-label != "",
            },
            { label: root.on-home ? (root.play-view == 3 ? (root.rig-running ? "STOP" : "RUN") : root.play-view > 0 ? "—" : "RECENT") : root.transport-action == "" ? "—" : "" + root.transport-action, active: (!root.on-home && root.transport-label == "RUNNING") || (root.on-home && root.play-view == 3 && root.rig-running) },
            { label: root.has-mixer ? "MIXER" : "—", active: false },
        ];
        // Both driven live from `theme::ThemeColor` every tick (see
        // Settings' color wheel, `active-kind == 25` below) --
        // recolors every `root.accent`/`root.screen-bg` reference in
        // this whole file at once, not just Settings' own panel.
        accent: root.live-accent;
        screen-bg: root.live-bg;
        screen-ink: root.live-ink;
        // Retro's full-screen game view -- see `DeviceFrame.hide-chrome`'s
        // own doc comment.
        boot-screen: root.splash-active;
        hide-chrome: root.splash-active || (!root.on-home && ((root.active-kind == 30 && !root.retro-menu-visible) || (root.active-kind == 43 || root.active-kind == 44 || root.active-kind == 45)));
        in-out property <color> live-accent: #FFA21F;
        in-out property <color> live-bg: #000000;
        // The active app's own text-ink color (white by default,
        // dark for a light-bodied app) -- see `ParamListColumn.ink`.
        // Home/launcher and Settings' own wheel stay plain white,
        // same as before; only an app with its own fixed palette
        // (see `app_palette` in Rust) overrides this.
        in-out property <color> live-ink: #FFFFFF;

        in-out property <bool> on-home: true;
        in-out property <string> active-app-name: "";
        in-out property <string> transport-label: "";
        in-out property <string> transport-action: "";
        in-out property <bool> pad-lock-available: false;
        in-out property <bool> has-settings: true;
        in-out property <bool> has-mixer: true;
        in-out property <string> hint-text: "";
        hint-line: root.splash-active ? "" : root.hint-text;
        inline-hint: !root.on-home && root.active-kind == 47 && !(root.rove-full && root.rove-screen-shown) && !root.splash-active;
        hide-bar: root.on-home && root.home-tiles && root.play-view == 0;
        function-enabled: [!root.splash-active && (!root.on-home || !root.home-tiles || root.has-settings), !root.splash-active && (root.on-home || root.grid-mode-label != "" || root.pad-lock-available || root.midi-target-label != ""), !root.splash-active && (root.on-home || root.transport-action != ""), !root.splash-active && root.has-mixer];
        // Which app pads/notes currently go to -- "" when nothing's
        // armed. Names the playing instrument while any app is edited.
        in-out property <string> midi-target-label: "";
        in-out property <[string]> keyboard-options <=> self.key-target-options;
        in-out property <int> keyboard-choice <=> self.key-target-index;
        callback keyboard-target-picked(int);
        key-target-selected(i) => { root.keyboard-target-picked(i); }
        key-target-current-available: !root.on-home && (root.pad-lock-available || root.play-surface);
        callback midi-arm-clicked();
        midi-arm-toggled => { root.midi-arm-clicked(); }
        // Non-"" while the active app claims F2 for its own grid mode
        // (see `App::grid_mode_label`) instead of the default MIDI Arm
        // behavior above -- the Sequencer's Step/Pad toggle today.
        in-out property <string> grid-mode-label: "";

        in-out property <[string]> home-names: [];
        in property <[int]> home-ids; in property <[bool]> home-running;
        in property <int> home-category; in property <int> home-total; in property <int> home-count;
        in property <string> home-title; in property <string> home-description; in property <string> home-family;
        callback play-dial-edited(int, int);
        callback home-scroll-to(float);
        in-out property <int> home-offset: 0;
        callback home-category-picked(int); callback home-open(int);
        // Home has two levels: the 4x2 tile grid, and (behind the Apps,
        // Files and Tools tiles) the launcher list.
        in-out property <bool> home-tiles: true;
        // Play (Home's PLAY tile): 0 off, 1 the hub, 2 the rigs, 3 a rig, 4 the picker.
        in-out property <int> play-view: 0;
        in-out property <int> play-sel: 0;
        in-out property <bool> in-rig: false;
        in-out property <string> play-recent: "";
        in-out property <[string]> rig-names: [];
        in-out property <[string]> rig-chains: [];
        in-out property <[string]> rig-tags: [];
        in-out property <int> rig-sel: 0;
        in-out property <string> rig-name: "";
        in-out property <[RigBox]> rig-boxes: [];
        // The Patch map.
        in-out property <[string]> map-tabs: [];
        in-out property <int> map-tab-sel: 0;
        in-out property <[MapBox]> map-boxes: [];
        in-out property <[MapCable]> map-cables: [];
        in-out property <string> map-zoom-title: "";
        in-out property <[MapRow]> map-zoom-rows: [];
        in-out property <string> map-choices-title: "";
        in-out property <[string]> map-choices: [];
        in-out property <string> map-status: "";
        callback map-tab-picked(int); callback map-new-patch(); callback map-add-app();
        callback map-box-dragged(int, length, length); callback map-box-tapped(int); callback map-box-held(int);
        callback map-zoom-back(); callback map-row-tapped(int); callback map-row-held(int);
        callback map-choice-picked(int); callback map-choices-cancel();
        in-out property <int> rig-box-sel: 0;
        in-out property <int> rig-top: 0;
        in-out property <bool> rig-running: false;
        in-out property <bool> rig-preset: false;
        in-out property <string> rig-status: "";
        in-out property <string> rig-pads: "";
        in-out property <string> picker-title: "";
        in-out property <[string]> picker-kinds: [];
        in-out property <int> picker-kind-sel: 0;
        in-out property <[string]> picker-items: [];
        in-out property <[string]> picker-descs: [];
        in-out property <int> picker-item-sel: 0;
        in-out property <string> picker-note: "";
        callback play-picked(int);
        callback rig-picked(int);
        callback rig-box-picked(int);
        callback rig-box-held(int);
        callback rig-save(bool);
        callback picker-kind(int);
        callback picker-item(int);
        in-out property <int> home-tile: 0;
        callback home-tile-picked(int); callback home-tile-focused(int);
        in-out property <int> home-selected: 0;
        in-out property <bool> home-more-above: false;
        in-out property <bool> home-more-below: false;

        in-out property <string> r2-program;
        in-out property <string> r2-source;
        in-out property <string> r2-status;
        in-out property <[string]> r2-sections;
        in-out property <int> r2-section;
        in-out property <int> r2-layer;
        in-out property <int> r2-page;
        in-out property <int> r2-pages;
        in-out property <int> r2-sequence-page;
        in-out property <int> r2-velocity-track;
        in-out property <int> r2-selected;
        in-out property <[string]> r2-labels;
        in-out property <[string]> r2-values;
        in-out property <[float]> r2-norms;
        in-out property <[bool]> r2-keys;
        in-out property <bool> r2-dirty;
        in-out property <bool> r2-comparing;
        in-out property <float> r2-peak;
        in-out property <[string]> row-names: [];
        in-out property <[string]> row-values: [];
        in-out property <[bool]> row-is-group: [];
        in-out property <[float]> row-levels: [];
        in-out property <int> selected-row: 0;
        in-out property <bool> more-above: false;
        in-out property <bool> more-below: false;

        in-out property <int> navigation-delta: 0;
        in-out property <float> live-stick-x <=> self.stick-x;
        in-out property <float> live-stick-y <=> self.stick-y;
        navigation-pressed(direction) => {
            if direction == 0 { root.navigation-delta -= 1; }
            if direction == 2 { root.navigation-delta += 1; }
            if direction == 1 { root.knob2-delta += root.dpad-step; root.nav-x-delta += root.dpad-step; }
            if direction == 3 { root.knob2-delta -= root.dpad-step; root.nav-x-delta -= root.dpad-step; }
            if direction == 4 { root.knob1-clicked(); }
        }
        // While a play-surface app is up, the shoulders are its own held
        // buttons (read from l1-held/r1-held); clicks are only counted.
        shoulder-pressed(side) => {
            if root.play-surface { if side == 0 { root.l1-presses += 1; } else { root.r1-presses += 1; } }
            else if side == 0 { root.navigation-delta += 5; }
            else { root.knob1-clicked(); }
        }
        in property <bool> play-surface: false;
        stick-owned: root.play-surface;
        in-out property <int> l1-presses: 0;
        in-out property <int> r1-presses: 0;
        in-out property <int> live-stick-clicks <=> self.stick-clicks;
        in-out property <float> live-hand-l <=> self.hand-l;
        in-out property <float> live-hand-r <=> self.hand-r;
        in-out property <bool> live-l1-held <=> self.l1-held;
        in-out property <bool> live-r1-held <=> self.r1-held;
        in-out property <float> knob1-delta: 0;
        in-out property <float> knob2-delta: 0;
        // D-pad left/right, also counted into knob2-delta (see Input::nav_x)
        in-out property <int> nav-x-delta: 0;

        // Which bespoke visual (if any) the active app gets, beyond
        // the generic list every app already has -- 0 = generic list
        // only, full width (this covers Sequencer too: its own real
        // visual is the physical pad matrix lighting via
        // `live-pad-colors` below, not a side panel); 1 = Plaits
        // (engine dots + analyzer); 2 = Voltage (2x2 panel grid); 3 =
        // Analyzer (its own mode-switching panel); 4 = Cascade
        // (operator routing graph).
        in-out property <int> active-kind: 0;
        in property <int> studio-kind;in property <string> studio-title;in property <string> studio-subtitle;in property <string> studio-detail;
        in property <[string]> studio-labels;in property <[string]> studio-values;in property <[float]> studio-levels;in property <[float]> studio-wave;in property <[float]> studio-points;in property <float> studio-progress;in property <float> studio-peak;

        // --- Plaits-specific state (active-kind == 1) ---
        in-out property <string> plaits-engine-name: "";
        in-out property <int> plaits-engine-bank: 0;
        in-out property <int> plaits-engine-led: 0;
        property <[color]> plaits-bank-colors: [#b33168, #087c77, #8b5d17];
        in-out property <int> plaits-analyzer-kind: 0;
        in-out property <string> plaits-analyzer-name: "Spectrum";
        in-out property <[float]> plaits-spectrum: [];
        // Real connected-line-segment geometry (see
        // `polyline_segments`), not raw samples -- 4 parallel arrays,
        // one entry per segment: center x/y, length, rotation.
        in-out property <[float]> plaits-waveform-mid-x: [];
        in-out property <[float]> plaits-waveform-mid-y: [];
        in-out property <[float]> plaits-waveform-length: [];
        in-out property <[float]> plaits-waveform-angle: [];
        in-out property <float> plaits-peak-level: 0;
        in-out property <float> plaits-rms-level: 0;
        in-out property <string> plaits-pitch-name: "--";

        // --- Analyzer-specific state (active-kind == 3) -- same
        // shape as Plaits' own analyzer half, no engine dots. ---
        in-out property <int> analyzer-kind: 0;
        in-out property <string> analyzer-name: "Spectrum";
        in-out property <[float]> analyzer-spectrum: [];
        in-out property <[float]> analyzer-waveform-mid-x: [];
        in-out property <[float]> analyzer-waveform-mid-y: [];
        in-out property <[float]> analyzer-waveform-length: [];
        in-out property <[float]> analyzer-waveform-angle: [];
        in-out property <float> analyzer-peak-level: 0;
        in-out property <float> analyzer-rms-level: 0;
        in-out property <string> analyzer-pitch-name: "--";

        // --- Voltage-specific state (active-kind == 2): the real
        // 2x2 Oscillators/Filter/Amp-Envelope/LFO panel grid, each as
        // real connected-line-segment geometry (see
        // `polyline_segments`) -- 4 parallel arrays per curve.
        in-out property <[float]> voltage-oscillator-mid-x: [];
        in-out property <[float]> voltage-oscillator-mid-y: [];
        in-out property <[float]> voltage-oscillator-length: [];
        in-out property <[float]> voltage-oscillator-angle: [];
        in-out property <[float]> voltage-filter-mid-x: [];
        in-out property <[float]> voltage-filter-mid-y: [];
        in-out property <[float]> voltage-filter-length: [];
        in-out property <[float]> voltage-filter-angle: [];
        in-out property <float> voltage-filter-cutoff-frac: 0;
        in-out property <bool> voltage-filter-has-swept: false;
        in-out property <float> voltage-filter-swept-frac: 0;
        in-out property <[float]> voltage-amp-env-mid-x: [];
        in-out property <[float]> voltage-amp-env-mid-y: [];
        in-out property <[float]> voltage-amp-env-length: [];
        in-out property <[float]> voltage-amp-env-angle: [];
        in-out property <[float]> voltage-lfo-mid-x: [];
        in-out property <[float]> voltage-lfo-mid-y: [];
        in-out property <[float]> voltage-lfo-length: [];
        in-out property <[float]> voltage-lfo-angle: [];
        in-out property <string> voltage-preset;

        // --- Cascade-specific state (active-kind == 4): the real FM
        // operator-routing graph. ---
        in-out property <string> cascade-algorithm-name: "";
        in-out property <[bool]> cascade-carriers: [];
        in-out property <[float]> cascade-connection-mid-x: [];
        in-out property <[float]> cascade-connection-mid-y: [];
        in-out property <[float]> cascade-connection-length: [];
        in-out property <[float]> cascade-connection-angle: [];
        in-out property <int> cascade-feedback-op: -1;

        // --- Anemone-specific state (active-kind == 29): its own
        // dedicated botanical panel (see `BloomVisual`/
        // `BloomPalette`) -- Madness keeps the shared "Shape" look
        // below since it wasn't asked to change.
        in-out property <int> bloom-shape-index: 0;
        in-out property <bool> bloom-running: false;
        in-out property <string> bloom-pattern-name: "Spiral";
        in-out property <[float]> bloom-outer-x: [];
        in-out property <[float]> bloom-outer-y: [];
        in-out property <[bool]> bloom-outer-active: [];
        in-out property <[bool]> bloom-outer-lit: [];
        in-out property <[float]> bloom-outer-flash-angle: [];
        in-out property <[bool]> bloom-outer-flash-active: [];
        in-out property <[float]> bloom-inner-x: [];
        in-out property <[float]> bloom-inner-y: [];
        in-out property <[bool]> bloom-inner-lit: [];
        in-out property <[float]> bloom-inner-frac: [];
        in-out property <[float]> bloom-line-mid-x: [];
        in-out property <[float]> bloom-line-mid-y: [];
        in-out property <[float]> bloom-line-length: [];
        in-out property <[float]> bloom-line-angle: [];

        // --- Madness-specific state (active-kind == 5): the real
        // orbiting-dots clock face, still on the shared "Shape" look
        // (see `ShapeVisual`). Flattened into parallel arrays (Slint
        // has no array-of-struct property type).
        in-out property <[float]> shape-outer-x: [];
        in-out property <[float]> shape-outer-y: [];
        in-out property <[bool]> shape-outer-active: [];
        in-out property <[bool]> shape-outer-lit: [];
        in-out property <[float]> shape-inner-x: [];
        in-out property <[float]> shape-inner-y: [];
        in-out property <[bool]> shape-inner-lit: [];
        in-out property <bool> shape-closed: false;
        in-out property <bool> shape-running: false;
        // The connecting web (Harmony-Bloom-style glow lines) --
        // derived once per frame from the same `shape-inner-x/y`
        // points above (see the `SlintExtra::Shape` match arm), same
        // "fraction of radius, angle in degrees" convention every
        // other rotated line-segment visual in this file uses
        // (Magnito's loop trace, Voltage's curves, ...).
        in-out property <[float]> shape-inner-line-mid-x: [];
        in-out property <[float]> shape-inner-line-mid-y: [];
        in-out property <[float]> shape-inner-line-length: [];
        in-out property <[float]> shape-inner-line-angle: [];
        // One flash line per *lit* outer dot, center to that dot --
        // same fraction-of-radius convention, length always 1.0 since
        // outer dots sit exactly on the boundary ring.
        in-out property <[float]> shape-outer-flash-angle: [];
        in-out property <[bool]> shape-outer-flash-active: [];

        // --- Nebula-specific state (active-kind == 6): the real
        // gravity-well particle arena. ---
        in-out property <[float]> nebula-well-x: [];
        in-out property <[float]> nebula-well-y: [];
        in-out property <[bool]> nebula-well-active: [];
        in-out property <[bool]> nebula-well-lit: [];
        in-out property <[float]> nebula-particle-x: [];
        in-out property <[float]> nebula-particle-y: [];
        in-out property <[float]> nebula-particle-brightness: [];

        // --- Tape-specific state (active-kind == 7): 4 real track
        // lanes + playhead. ---
        in-out property <[string]> tape-track-status: [];
        in-out property <[int]> tape-track-kind: [];
        in-out property <float> tape-playhead-frac: 0;

        // --- Pam's-specific state (active-kind == 8): the real CV
        // monitor scope for the browsed channel. ---
        in-out property <int> pams-channel-index: 0;
        in-out property <[float]> pams-history: [];
        in-out property <float> pams-value: 0;

        // --- Singularity-specific state (active-kind == 9): the real
        // chaotic orbiting point. ---
        in-out property <float> orbit-x: 0;
        in-out property <float> orbit-y: 0;
        in-out property <float> orbit-value: 0;

        // --- Prism-specific state (active-kind == 10): the real
        // tap-time/rate map. ---
        in-out property <[float]> prism-tick-x: [];
        in-out property <[float]> prism-tick-height: [];
        in-out property <string> prism-caption: "";

        // --- Nautilus-specific state (active-kind == 11): the real
        // 8-line delay network + mode/Chroma/Sonar state. ---
        property <[color]> nautilus-mode-colors: [
            #4090E0, #B060E0, #30C0A0, #E0C030, #FF4D4D, #E060A0,
        ];
        in-out property <string> nautilus-delay-mode-name: "";
        in-out property <int> nautilus-delay-mode-index: 0;
        in-out property <string> nautilus-feedback-mode-name: "";
        in-out property <int> nautilus-feedback-mode-index: 0;
        in-out property <string> nautilus-chroma-name: "";
        in-out property <int> nautilus-chroma-index: 0;
        in-out property <bool> nautilus-frozen: false;
        in-out property <float> nautilus-feedback-amount: 0;
        in-out property <[float]> nautilus-line-level: [];
        in-out property <[bool]> nautilus-line-pulse: [];
        in-out property <[bool]> nautilus-line-active: [];

        // --- Sequencer-specific state (active-kind == 12): the real
        // on-screen 4x4 step grid. ---
        in-out property <string> sequencer-header: "";
        in-out property <[bool]> sequencer-step-active: [];
        in-out property <[bool]> sequencer-step-trimmed: [];
        in-out property <[bool]> sequencer-step-playhead: [];
        in-out property <[bool]> sequencer-step-focused: [];
        in-out property <[string]> sequencer-step-label: [];
        // Pattern bank strip + Song arrangement strip -- always shown
        // above the step grid/pad bank, since which pattern is live
        // (and where a running Song is) matters regardless of which
        // track/pad you're currently focused on.
        in-out property <int> sequencer-current-pattern: 0;
        in-out property <int> sequencer-num-patterns: 8;
        in-out property <bool> sequencer-song-mode: false;
        in-out property <int> sequencer-song-pos: 0;
        in-out property <int> sequencer-song-length: 8;
        in-out property <[int]> sequencer-song-slot-pattern: [];
        in-out property <[int]> sequencer-song-slot-repeats: [];
        // Pad Perform's own 4x4 bank -- replaces the step grid above
        // while active (see the `sequencer-pad-perform` gate below).
        in-out property <bool> sequencer-pad-perform: false;
        in-out property <int> sequencer-last-touched-pad: 0;
        in-out property <[bool]> sequencer-pad-loaded: [];

        // --- Clouds-specific state (active-kind == 13): the real
        // playback-mode indicator + granular output monitor. ---
        property <[color]> clouds-mode-colors: [#5CF07A, #FF4D4D, #E0C030, #4090E0];
        in-out property <int> clouds-mode: 0;
        in-out property <string> clouds-mode-name: "";
        in-out property <bool> clouds-frozen: false;
        in-out property <[float]> clouds-waveform-mid-x: [];
        in-out property <[float]> clouds-waveform-mid-y: [];
        in-out property <[float]> clouds-waveform-length: [];
        in-out property <[float]> clouds-waveform-angle: [];

        // --- Beads-specific state (active-kind == 14): the real
        // grain cloud -- a scrolling capture-buffer snapshot with
        // each currently active grain plotted at its real read
        // position, sized/glowing by its real envelope amplitude. ---
        in-out property <string> beads-mode-name: "";
        in-out property <bool> beads-frozen: false;
        in-out property <bool> beads-delay-mode: false;
        in-out property <[float]> beads-waveform-mid-x: [];
        in-out property <[float]> beads-waveform-mid-y: [];
        in-out property <[float]> beads-waveform-length: [];
        in-out property <[float]> beads-waveform-angle: [];
        in-out property <[float]> beads-grain-x: [];
        in-out property <[float]> beads-grain-brightness: [];

        // --- Umbra-specific state (active-kind == 15): the real
        // category badge + oscilloscope + per-algorithm parameter
        // meters. ---
        property <[color]> black-hole-category-colors: [
            #4090E0, #B060E0, #30C0A0, #E0C030, #FF4D4D, #E060A0, #FF9040, #5CF07A, #C0C0C0,
        ];
        in-out property <string> black-hole-algorithm-name: "";
        in-out property <string> black-hole-category-name: "";
        in-out property <int> black-hole-category-index: 0;
        in-out property <bool> black-hole-clip: false;
        in-out property <[float]> black-hole-waveform-mid-x: [];
        in-out property <[float]> black-hole-waveform-mid-y: [];
        in-out property <[float]> black-hole-waveform-length: [];
        in-out property <[float]> black-hole-waveform-angle: [];
        in-out property <[string]> black-hole-param-labels: [];
        in-out property <[float]> black-hole-param-values: [];
        in-out property <[bool]> black-hole-param-bold: [];

        // --- Queen of Pentacles-specific state (active-kind == 16):
        // the real chaotic-map trajectory + live CV/Gate/Delta output
        // state. ---
        in-out property <string> qop-map-name: "";
        in-out property <float> qop-r: 0;
        in-out property <bool> qop-frozen: false;
        in-out property <[float]> qop-trajectory-mid-x: [];
        in-out property <[float]> qop-trajectory-mid-y: [];
        in-out property <[float]> qop-trajectory-length: [];
        in-out property <[float]> qop-trajectory-angle: [];
        in-out property <float> qop-cv: 0;
        in-out property <float> qop-smooth-cv: 0;
        in-out property <bool> qop-gate: false;
        in-out property <string> qop-gate-mode-name: "";
        in-out property <float> qop-delta: 0;
        in-out property <float> qop-threshold: 0;

        // --- Natural Gate-specific state (active-kind == 17): the
        // real per-channel envelope trace + gate-open/hit state. ---
        in-out property <[float]> ng-ch1-trace-mid-x: [];
        in-out property <[float]> ng-ch1-trace-mid-y: [];
        in-out property <[float]> ng-ch1-trace-length: [];
        in-out property <[float]> ng-ch1-trace-angle: [];
        in-out property <float> ng-ch1-now: 0;
        in-out property <float> ng-ch1-open: 0;
        in-out property <bool> ng-ch1-hit: false;
        in-out property <[float]> ng-ch2-trace-mid-x: [];
        in-out property <[float]> ng-ch2-trace-mid-y: [];
        in-out property <[float]> ng-ch2-trace-length: [];
        in-out property <[float]> ng-ch2-trace-angle: [];
        in-out property <float> ng-ch2-now: 0;
        in-out property <float> ng-ch2-open: 0;
        in-out property <bool> ng-ch2-hit: false;

        // --- Turing Machine-specific state (active-kind == 18): the
        // real 16-bit shift register + Locks-derived lock state. ---
        in-out property <[bool]> tm-bits: [];
        in-out property <int> tm-active-len: 16;
        in-out property <int> tm-write-index: 0;
        in-out property <bool> tm-pulse: false;
        in-out property <float> tm-cv: 0;
        in-out property <float> tm-keep-probability: 0;
        in-out property <bool> tm-inverted-feedback: false;
        in-out property <bool> tm-double-locked: false;

        // --- Rainmaker-specific state (active-kind == 19): the real
        // 16-tap timing map. ---
        in-out property <string> rm-groove-name: "";
        in-out property <float> rm-groove-amount: 0;
        in-out property <string> rm-grid-label: "";
        in-out property <float> rm-beats-spanned: 1;
        in-out property <[float]> rm-tap-time: [];
        in-out property <[float]> rm-tap-level: [];
        in-out property <[float]> rm-tap-pan: [];
        in-out property <[bool]> rm-tap-muted: [];

        // --- StarLab-specific state (active-kind == 20): the real
        // oscilloscope + texture/LFO/tank-energy state. ---
        property <[color]> starlab-texture-colors: [#4090E0, #B060E0, #30C0A0];
        in-out property <string> starlab-texture-name: "";
        in-out property <int> starlab-texture-index: 0;
        in-out property <bool> starlab-infinite: false;
        in-out property <bool> starlab-karplus: false;
        in-out property <float> starlab-lfo-phase: 0;
        in-out property <float> starlab-tank-energy: 0;
        in-out property <[float]> starlab-waveform-mid-x: [];
        in-out property <[float]> starlab-waveform-mid-y: [];
        in-out property <[float]> starlab-waveform-length: [];
        in-out property <[float]> starlab-waveform-angle: [];

        // --- Warps-specific state (active-kind == 21): real carrier/
        // modulator/output traces, or a vocoder band meter when that
        // algorithm slot is engaged. ---
        in-out property <string> warps-algorithm-name: "";
        in-out property <bool> warps-is-vocoder: false;
        in-out property <bool> warps-vocoder-frozen: false;
        in-out property <bool> warps-osc-enabled: false;
        in-out property <string> warps-osc-waveform-name: "";
        in-out property <[float]> warps-carrier-mid-x: [];
        in-out property <[float]> warps-carrier-mid-y: [];
        in-out property <[float]> warps-carrier-length: [];
        in-out property <[float]> warps-carrier-angle: [];
        in-out property <[float]> warps-modulator-mid-x: [];
        in-out property <[float]> warps-modulator-mid-y: [];
        in-out property <[float]> warps-modulator-length: [];
        in-out property <[float]> warps-modulator-angle: [];
        in-out property <[float]> warps-output-mid-x: [];
        in-out property <[float]> warps-output-mid-y: [];
        in-out property <[float]> warps-output-length: [];
        in-out property <[float]> warps-output-angle: [];
        in-out property <[float]> warps-vocoder-bands: [];

        // --- Mixer-specific state (active-kind == 22): real per-
        // channel strips -- fader position plus a live VU peak. ---
        in-out property <float> mixer-master: 1;
        in-out property <[float]> mixer-fader: [];
        in-out property <[float]> mixer-live: [];
        in-out property <[string]> mixer-names: [];
        in-out property <[string]> mixer-dbs: [];
        in-out property <[bool]> mixer-muted: [];
        in-out property <[bool]> mixer-solo: [];
        in-out property <[bool]> mixer-armed: [];
        in-out property <bool> mixer-studio-recording: false;
        in-out property <int> mixer-selected: -1;
        in-out property <string> mixer-master-db: "";
        callback mixer-touched(int, int, int);

        // --- CV Out-specific state (active-kind == 23): real per-
        // channel output levels (manual offset + external modulation,
        // the same value actually sent as a MIDI CC). ---
        in-out property <int> cv-out-midi-channel: 1;
        in-out property <[float]> cv-out-levels: [];

        // --- Magnito-specific state (active-kind == 24): the real
        // hysteresis-loop XY trace + tape-character state. ---
        in-out property <[float]> magnito-loop-mid-x: [];
        in-out property <[float]> magnito-loop-mid-y: [];
        in-out property <[float]> magnito-loop-length: [];
        in-out property <[float]> magnito-loop-angle: [];
        in-out property <float> magnito-bias: 0;
        in-out property <bool> magnito-unlimited: false;
        in-out property <[float]> magnito-wobble-mid-x: [];
        in-out property <[float]> magnito-wobble-mid-y: [];
        in-out property <[float]> magnito-wobble-length: [];
        in-out property <[float]> magnito-wobble-angle: [];
        in-out property <float> magnito-wow-flutter-depth: 0;
        in-out property <float> magnito-hiss-level: 0;
        in-out property <float> magnito-wear: 0;
        in-out property <bool> magnito-dropout: false;
        in-out property <float> magnito-output-peak: 0;

        in-out property <int> settings-section;
        in-out property <string> settings-detail;
        in-out property <string> settings-value;
        in-out property <string> settings-help;
        in-out property <string> settings-output;
        in-out property <string> settings-input;
        in-out property <int> settings-count;
        // --- Settings' color wheel (active-kind == 25): hue +
        // saturation picked directly off the wheel below, brightness
        // browsed via the ordinary list -- see `ThemeExtra`. ---
        in-out property <bool> theme-editing-bg: false;
        in-out property <string> theme-hex: "";
        in-out property <float> theme-marker-x: 0;
        in-out property <float> theme-marker-y: 0;
        in-out property <color> theme-accent-swatch: #5CF07A;
        in-out property <color> theme-bg-swatch: #000000;
        callback theme-wheel-picked(float, float);
        in property <bool> ch-ending;in property <int> ch-queued-pad;in property <bool> ch-sync;in property <bool> ch-fit-samples;in property <int> ch-grid;in property <float> ch-sample-beats;in property <float> ch-backing-beats;in property <float> ch-beat-position;
        in property <[string]> ch-library-files;in property <[int]> ch-library-ids;in property <int> ch-library-selected;in property <string> ch-erase;in property <bool> ch-loaded-backing;in property <string> ch-backing-name;
        in property <int> ch-view;in property <int> ch-pad;in property <int> ch-bank;in property <int> ch-banks;in property <int> ch-count;
        in property <string> ch-filename;in property <string> ch-status;
        in property <[string]> ch-names;in property <[bool]> ch-loaded;in property <[float]> ch-heads;
        in property <[float]> ch-zoom-wave;in property <float> ch-wave-zoom;in property <float> ch-wave-start;in property <float> ch-source-seconds;
        in property <[float]> ch-wave;in property <[float]> ch-markers;
        in property <float> ch-seconds;in property <bool> ch-previewing;in property <float> ch-preview-head;
        in property <bool> ch-beat;in property <float> ch-bpm;in property <string> ch-beat-pattern;
        in property <bool> ch-armed;in property <bool> ch-recording;in property <bool> ch-looping;in property <float> ch-loop-head;
        in property <[string]> ch-rows;in property <[string]> ch-values;in property <int> ch-selected;
        callback library-search(string);
        callback screen-touched(float, float);
        callback parameter-touched(int, int);
        callback menu-scroll-to(float);
        callback menu-page-picked(int);
        callback menu-slid(int, float);
        in-out property <int> menu-total: 0;
        in-out property <int> menu-top: 0;
        in-out property <int> menu-visible: 0;

        // --- Tonestack-specific state (active-kind == 26): the real
        // post-chain output waveform + level/gate telemetry. ---
        in-out property <string> tonestack-voicing-name: "";
        in-out property <[float]> tonestack-waveform-mid-x: [];
        in-out property <[float]> tonestack-waveform-mid-y: [];
        in-out property <[float]> tonestack-waveform-length: [];
        in-out property <[float]> tonestack-waveform-angle: [];
        in-out property <float> tonestack-output-peak: 0;
        in-out property <bool> tonestack-gate-closed: false;

        // --- Sample Drum-specific state (active-kind == 27): the
        // real per-channel output waveform + slice position. ---
        in-out property <int> sample-drum-channel: 0;
        in-out property <string> sample-drum-sample-name: "";
        in-out property <int> sample-drum-num-slices: 1;
        in-out property <int> sample-drum-step-index: 0;
        in-out property <[float]> sample-drum-waveform-mid-x: [];
        in-out property <[float]> sample-drum-waveform-mid-y: [];
        in-out property <[float]> sample-drum-waveform-length: [];
        in-out property <[float]> sample-drum-waveform-angle: [];
        // The *source* sample's own waveform (0..1 peaks) and slice
        // cut points (0..1 fractions of the sample), for the slice
        // view -- see `SampleDrumExtra::source_waveform`/
        // `slice_bounds`. Distinct from the live-output waveform
        // above, which is what's actually sounding right now.
        in-out property <[float]> sample-drum-source-waveform: [];
        in-out property <[float]> sample-drum-slice-lowers: [];
        in-out property <[float]> sample-drum-slice-uppers: [];

        in property <bool> scale-visible;
        in property <string> scale-name;
        in property <string> scale-root;
        in property <string> scale-notes;
        in property <[bool]> scale-keys;
        in property <[string]> portal-sources; in property <[string]> portal-targets;
        in property <[float]> portal-amounts; in property <[float]> portal-levels;
        in property <[bool]> portal-enabled; in property <int> portal-cable;
        in property <bool> portal-active; in property <string> portal-status;
        in property <[float]> forge-wave;
        in property <[float]> forge-starts;
        in property <[float]> forge-ends;
        in property <[float]> forge-levels;
        in property <[string]> forge-labels;
        in property <string> forge-name;
        in property <string> forge-status;
        in property <string> forge-mode;
        in property <string> forge-source;
        in property <int> forge-chunk;
        in property <bool> forge-busy;
        in property <bool> forge-recording;
        in property <float> forge-duration;

        // --- Oracle (active-kind == 35): see `OracleExtra`. ---
        in property <string> oracle-patch-name;
        in property <string> oracle-kind-label;
        in property <int> oracle-mode;
        in property <[float]> oracle-node-x;
        in property <[float]> oracle-node-y;
        in property <[float]> oracle-node-w;
        in property <float> oracle-node-h: 12;
        in property <[string]> oracle-node-label;
        in property <[float]> oracle-node-activity;
        in property <[bool]> oracle-node-voice;
        in property <[float]> oracle-edge-mid-x;
        in property <[float]> oracle-edge-mid-y;
        in property <[float]> oracle-edge-length;
        in property <[float]> oracle-edge-angle;
        in property <int> oracle-forward-edges;
        in property <[float]> oracle-scope-mid-x;
        in property <[float]> oracle-scope-mid-y;
        in property <[float]> oracle-scope-length;
        in property <[float]> oracle-scope-angle;
        in property <[int]> oracle-snaps;
        in property <bool> oracle-morph-on;
        in property <float> oracle-morph;
        in property <string> oracle-info;
        in property <string> oracle-status;
        in property <bool> oracle-unstable;
        in property <string> oracle-explain;
        in property <string> oracle-thinking;
        in property <float> oracle-mic-level;
        // --- Pulsar (active-kind == 36): see `PulsarExtra`. ---
        in property <string> pulsar-genre;
        in property <float> pulsar-bpm: 120;
        in property <int> pulsar-slot;
        in property <int> pulsar-playing-slot: -1;
        in property <[bool]> pulsar-slot-filled;
        in property <bool> pulsar-in-fill;
        in property <int> pulsar-bar;
        in property <int> pulsar-bars: 1;
        in property <string> pulsar-pad-mode;
        in property <bool> pulsar-record;
        in property <[string]> pulsar-lane-names;
        in property <int> pulsar-lane;
        in property <[bool]> pulsar-lane-locked;
        in property <[bool]> pulsar-lane-muted;
        in property <[float]> pulsar-lane-flash;
        in property <[float]> pulsar-cell-vel;
        in property <[int]> pulsar-cell-mark;
        in property <int> pulsar-playhead: -1;
        in property <int> pulsar-cursor-lane: -1;
        in property <int> pulsar-cursor-col: -1;
        in property <float> pulsar-swing: 50;
        in property <float> pulsar-peak;
        in property <string> pulsar-status;
        // --- Controller app (active-kind == 39): see `ControllerExtra`. ---
        in property <string> ctl-name;
        in property <bool> ctl-connected;
        in property <string> ctl-map;
        in property <string> ctl-learning;
        in property <[bool]> ctl-buttons;
        in property <[float]> ctl-axes;
        in property <string> ctl-status;
        // --- Shared play column (src/play_kit.rs), in place of the list. ---
        in property <bool> pc-active;
        in property <string> pc-layer;
        in property <[string]> pc-dial-labels;
        in property <[string]> pc-dial-values;
        in property <[float]> pc-dial-norms;
        in property <[int]> pc-dial-knobs;
        in property <string> pc-knob2-extra;
        in property <[string]> pc-pad-labels;
        in property <[int]> pc-pad-state;
        in property <float> pc-stick-x;
        in property <float> pc-stick-y;
        in property <string> pc-stick-label;
        in property <float> pc-hand-l;
        in property <float> pc-hand-r;
        in property <string> pc-hand-l-label;
        in property <string> pc-hand-r-label;
        in property <string> pc-line;
        in property <string> pc-status;
        // --- Tinkertone (active-kind == 37): see `TinkertoneExtra`. ---
        in property <[bool]> tt-keys-held;
        in property <int> tt-window;
        in property <bool> tt-bass-layer;
        in property <int> tt-bass-held: -1;
        in property <int> tt-bass-sounding: -1;
        in property <int> tt-preset;
        in property <[string]> tt-preset-tones;
        in property <bool> tt-vibrato;
        in property <bool> tt-sustain;
        in property <string> tt-rhythm;
        in property <float> tt-tempo: 120;
        in property <bool> tt-playing;
        in property <bool> tt-synchro;
        in property <bool> tt-fill;
        in property <string> tt-bass-mode;
        in property <bool> tt-line-rec;
        in property <[int]> tt-line;
        in property <int> tt-line-pos: -1;
        in property <string> tt-chord;
        in property <int> tt-step;
        in property <int> tt-steps: 16;
        in property <int> tt-steps-per-beat: 4;
        in property <int> tt-bar;
        in property <[float]> tt-drum-flash;
        in property <float> tt-volume;
        in property <float> tt-accomp;
        in property <float> tt-peak;
        in property <[float]> filter-xyz;
        in property <[float]> filter-wave;
        in property <string> filter-source;
        in property <string> filter-mode;
        in property <bool> filter-enabled;
        in property <[float]> collection-terrain;
        in property <[float]> collection-visual-lines;
        in property <int> collection-kind;
        in property <[float]> collection-controls;
        in property <[float]> collection-buffer;
        in property <[float]> collection-tracks;
        in property <[float]> collection-voice-phases;
        in property <[float]> collection-notes;
        in property <[float]> collection-genes;
        in property <[string]> collection-library-files;in property <[int]> collection-library-ids;in property <int> collection-library-selected;in property <bool> collection-has-library;in property <bool> collection-library-previewing;
        in property <[string]> collection-files;
        in property <[string]> collection-source-names;
        in property <string> collection-reference;
        in property <string> collection-instrument;
        in property <bool> collection-frozen;
        in property <bool> collection-alternate;

        in property <string> collection-status;
        in property <string> collection-source;
        in property <string> collection-hint;
        in property <[float]> collection-wave;
        in property <[float]> collection-spectrum;
        in property <[float]> collection-levels;
        in property <[bool]> collection-pads;
        in property <float> collection-peak;
        in property <float> collection-rms;
        in property <float> collection-phase;
        in property <float> collection-duration;
        in property <int> collection-step;
        in property <bool> collection-recording;
        in property <bool> collection-playing;
        // --- Retro-specific state (active-kind == 30): the NES's own
        // real rendered frame, straight from `tetanes_core` -- see
        // `RetroExtra`. ---
        // --- Atlas (active-kind == 42): see `AtlasExtra`. ---
        in property <string> atlas-name;
        in property <string> atlas-category;
        in property <string> atlas-description;
        in property <string> atlas-index;
        in property <[string]> atlas-macro-names;
        in property <[float]> atlas-macro-values;
        in property <[bool]> atlas-macro-used;
        in property <float> atlas-morph;
        in property <int> atlas-states: 1;
        in property <string> atlas-morph-label;
        in property <bool> atlas-spectrum-view: true;
        in property <[float]> atlas-spectrum;
        in property <[float]> atlas-scope-mid-x;
        in property <[float]> atlas-scope-mid-y;
        in property <[float]> atlas-scope-length;
        in property <[float]> atlas-scope-angle;
        in property <string> atlas-voices;
        in property <float> atlas-load;
        in property <string> atlas-depth;
        in property <string> atlas-status;
        // --- Grid (active-kind == 41): a monospace text panel ---
        in property <string> rove-kicker;
        in property <string> rove-title;
        in property <string> rove-layer;
        in property <string> rove-trace-path;
        in property <string> rove-fill-path;
        in property <string> rove-dim-path;
        in property <float> rove-fill-alpha: 0.85;
        in property <int> rove-picture-height: 160;
        in property <bool> rove-tall: false;
        in property <int> rove-picture-width: 760;
        in property <bool> rove-split: false;
        in property <string> rove-action: "";
        callback rove-action-pressed();
        in property <image> rove-screen;
        in property <bool> rove-screen-shown: false;
        // The app's own screen filling the panel (O&C, norns): a tap leaves it.
        in-out property <bool> rove-full: false;
        in property <bool> rove-surface: false;
        callback surface-touched(float, float, bool);
        in property <string> rove-accent-path;
        in property <[color]> rove-leds;
        in property <int> rove-led-active;
        in property <string> rove-tag-left;
        in property <string> rove-tag-right;
        in property <[string]> rove-dial-labels;
        in property <[string]> rove-dial-values;
        in property <[string]> rove-dial-subs;
        in property <[float]> rove-dial-norms;
        in property <[int]> rove-dial-focus;
        in property <string> rove-footer;
        in property <float> rove-level;
        in property <string> rove-level-text;
        in property <string> grid-caption;
        in property <string> grid-title;
        in property <[string]> grid-cells;
        in property <[float]> grid-col-x;
        in property <int> grid-cols: 1;
        in property <int> grid-rows;
        in property <int> grid-highlight: -1;
        in property <string> grid-footer;
        in property <float> grid-meter: -1;
        // --- Norns (active-kind == 40): the script's own screen ---
        in property <image> norns-frame;
        in property <string> norns-title;
        in property <string> norns-mode;
        in property <string> norns-status;
        in property <float> norns-peak;
        in-out property <string> retro-console-name: "NES";
        in-out property <[string]> retro-consoles;
        in-out property <string> retro-rom-name: "";
        in-out property <bool> retro-running: false;
        in-out property <bool> retro-menu-visible: true;
        in-out property <string> retro-status: "";
        in-out property <image> retro-frame;
        // A Kids app's own full screen (active-kind 43).
        in-out property <image> screen-frame;
        in property <float> frame-width: 640;
        in property <float> frame-height: 360;
        in property <string> retro-loaded-name;
        in property <int> retro-rom-count;
        in property <bool> retro-has-frame;

        // --- Visualizer-specific state (active-kind == 28): the
        // real analyzer readout (scene-kind == 0) or one of the two
        // audio-reactive pixel-art scenes (see `VisualizerExtra`). ---
        in-out property <int> visualizer-mode-kind: 0;
        in-out property <string> visualizer-mode-name: "";
        in-out property <[float]> visualizer-spectrum: [];
        in-out property <[float]> visualizer-waveform-mid-x: [];
        in-out property <[float]> visualizer-waveform-mid-y: [];
        in-out property <[float]> visualizer-waveform-length: [];
        in-out property <[float]> visualizer-waveform-angle: [];
        in-out property <float> visualizer-peak-level: 0;
        in-out property <float> visualizer-rms-level: 0;
        in-out property <string> visualizer-pitch-name: "--";
        in-out property <int> visualizer-scene-kind: 0;
        in-out property <string> visualizer-scene-name: "Off";
        in-out property <float> visualizer-bass-level: 0;
        in-out property <float> visualizer-treble-level: 0;
        in-out property <float> visualizer-beat-pulse: 0;
        in-out property <float> visualizer-car-x: 0;
        in-out property <bool> visualizer-cat-paw-left: true;
        in-out property <bool> visualizer-monitor-on: false;

        // --- Real engine-load readout (Settings > Show CPU Usage) --
        // see `MixBus::load`'s own doc comment for exactly what this
        // measures (this simulator's own real processing cost versus
        // real-time, not a cycle-accurate STM32H7 model). ---
        in-out property <bool> cpu-visible: false;
        in-out property <float> cpu-load-pct: 0;

        // Re-exposed so Rust can hook them: callbacks/properties
        // declared on the inherited `DeviceFrame` aren't automatically
        // visible to this component's own generated Rust API.
        out property <length> live-display-width: root.display-width;
        out property <length> live-display-height: root.display-height;
        callback pad-toggled(int, bool);
        pad-pressed(i, down) => { root.pad-toggled(i, down); }
        callback knob1-clicked();
        callback knob2-clicked();
        knob1-pressed => { root.knob1-clicked(); }
        knob2-pressed => { root.knob2-clicked(); }
        callback f-clicked(int);
        f-pressed(i) => { root.f-clicked(i); }
        callback f-down(int, bool);
        f-held(i, down) => { root.f-down(i, down); }
        // The Deck: hold HOME and the 16 pads are app slots (8 pinned, 8 recent). It stays open until an app is picked or HOME is pressed again.
        in-out property <bool> deck-open: false;
        // Hold a Rove dial: the mod sheet.
        in-out property <[float]> rove-dial-mod: [];
        in-out property <[float]> rove-dial-mod-now: [];
        in-out property <bool> mod-open: false;
        in-out property <string> mod-title: "";
        in-out property <string> mod-note: "";
        in-out property <[string]> mod-rows: [];
        in-out property <[string]> mod-values: [];
        in-out property <int> mod-sel: 0;
        callback rove-dial-held(int);
        callback mod-row-picked(int);
        callback mod-row-edited(int, int);
        callback mod-remove();
        callback mod-close();
        in-out property <[string]> deck-names: [];
        in-out property <[bool]> deck-pinned: [];
        in-out property <int> deck-current: -1;
        in-out property <int> deck-pressed: -1;
        callback deck-picked(int);
        callback deck-pin(int);
        in-out property <angle> live-knob1-angle <=> self.knob1-angle;
        in-out property <angle> live-knob2-angle <=> self.knob2-angle;
        in-out property <[color]> live-pad-colors: [
            #232323, #232323, #232323, #232323,
            #232323, #232323, #232323, #232323,
            #232323, #232323, #232323, #232323,
            #232323, #232323, #232323, #232323,
        ];
        pad-colors: root.live-pad-colors;

        if !root.splash-active : Rectangle {
        HorizontalLayout {
            // Retro's full-screen game view needs the video edge to
            // edge, not just chrome-free -- see `hide-chrome`'s doc
            // comment for the rest of this same fullscreen path.
            property <bool> retro-fullscreen: !root.on-home && ((root.active-kind == 30 && !root.retro-menu-visible) || (root.active-kind == 43 || root.active-kind == 44 || root.active-kind == 45));
            padding-left: self.retro-fullscreen ? 0px : 18px;
            padding-right: self.retro-fullscreen ? 0px : 18px;
            padding-top: self.retro-fullscreen ? 0px : 4px;
            spacing: self.retro-fullscreen ? 0px : 20px;

            if root.on-home && root.play-view == 1 : PlayHub {
                width: parent.width - 36px; selected: root.play-sel; accent: root.accent; ink: root.live-ink; paper: root.live-bg;
                app-count: root.home-total; recent-rig: root.play-recent;
                picked(i) => { root.play-picked(i); }
            }
            if root.on-home && root.play-view == 2 : RigList {
                width: parent.width - 36px; names: root.rig-names; chains: root.rig-chains; tags: root.rig-tags; selected: root.rig-sel;
                accent: root.accent; ink: root.live-ink; paper: root.live-bg;
                picked(i) => { root.rig-picked(i); }
            }
            if root.on-home && root.play-view == 3 : RigPanel {
                width: parent.width - 36px; name: root.rig-name; boxes: root.rig-boxes; top-count: root.rig-top; selected: root.rig-box-sel; running: root.rig-running; preset: root.rig-preset; status: root.rig-status; pads-label: root.rig-pads;
                accent: root.accent; ink: root.live-ink; paper: root.live-bg;
                box-picked(i) => { root.rig-box-picked(i); }
                box-held(i) => { root.rig-box-held(i); }
                save-pressed => { root.rig-save(false); }
                save-as-pressed => { root.rig-save(true); }
            }
            if root.on-home && root.play-view == 5 : MapPanel {
                width: parent.width - 36px;
                tabs: root.map-tabs; tab-sel: root.map-tab-sel; boxes: root.map-boxes; cables: root.map-cables;
                zoom-title: root.map-zoom-title; zoom-rows: root.map-zoom-rows; choices-title: root.map-choices-title; choices: root.map-choices; status: root.map-status;
                accent: root.accent; ink: root.live-ink; paper: root.live-bg;
                tab-picked(i) => { root.map-tab-picked(i); } new-patch => { root.map-new-patch(); } add-app => { root.map-add-app(); }
                box-dragged(i, dx, dy) => { root.map-box-dragged(i, dx, dy); } box-tapped(i) => { root.map-box-tapped(i); } box-held(i) => { root.map-box-held(i); }
                zoom-back => { root.map-zoom-back(); } row-tapped(i) => { root.map-row-tapped(i); } row-held(i) => { root.map-row-held(i); }
                choice-picked(i) => { root.map-choice-picked(i); } choices-cancel => { root.map-choices-cancel(); }
            }
            if root.on-home && root.play-view == 4 : RigPicker {
                width: parent.width - 36px; title: root.picker-title; kinds: root.picker-kinds; kind-sel: root.picker-kind-sel; items: root.picker-items; descs: root.picker-descs; item-sel: root.picker-item-sel; note: root.picker-note;
                accent: root.accent; ink: root.live-ink; paper: root.live-bg;
                kind-picked(i) => { root.picker-kind(i); }
                item-picked(i) => { root.picker-item(i); }
            }
            if root.on-home && root.home-tiles && root.play-view == 0 : HomeTiles {
                width: parent.width - 36px;
                pad: 0px;
                selected: root.home-tile;
                accent: root.accent;
                ink: root.live-ink;
                paper: root.live-bg;
                picked(i) => { root.home-tile-picked(i); }
                focused(i) => { root.home-tile-focused(i); }
            }
            if root.on-home && !root.home-tiles : LauncherPanel {
                width: parent.width - 36px;names:root.home-names;ids:root.home-ids;running:root.home-running;selected:root.home-selected;
                offset:root.home-offset;scroll-to(p)=>{root.home-scroll-to(p);}
                category:root.home-category;total:root.home-total;count:root.home-count;above:root.home-more-above;below:root.home-more-below;
                title:root.home-title;description:root.home-description;family:root.home-family;
                category-picked(i)=>{root.home-category-picked(i);} open-app(i)=>{root.home-open(i);}
            }
            // Anemone keeps its dedicated orbital layout; all other apps use
            // the shared parameter rail with their own ink, paper, and accent.
            if !root.on-home && root.active-kind != 47 && root.active-kind != 22 && root.active-kind != 29 && root.active-kind != 31 && root.active-kind != 32 && root.active-kind != 30 && root.active-kind != 25 && root.active-kind != 33 && root.active-kind != 34 && root.active-kind != 43 && root.active-kind != 44 && root.active-kind != 45 && !root.pc-active : ParamListColumn {
                width: root.active-kind == 0 ? parent.width - 36px : max(278px, (root.display-width - 56px) * 0.48);
                wide: root.active-kind == 0;
                row-names: root.row-names;
                row-values: root.row-values;
                row-is-group: root.row-is-group;
                row-levels: root.row-levels;
                selected-row: root.selected-row;
                more-above: root.more-above;
                more-below: root.more-below;
                accent: root.accent;
                ink: root.live-ink;
                instrument-style: true;
                row-picked(i) => { root.parameter-touched(i, 0); }
                row-adjusted(i, delta) => { root.parameter-touched(i, delta); }
                row-slid(i, f) => { root.menu-slid(i, f); }
                total: root.menu-total; top: root.menu-top; window-rows: root.menu-visible;
                scroll-to(f) => { root.menu-scroll-to(f); }
                page-picked(n) => { root.menu-page-picked(n); }
                paper: root.live-bg;
            }

            if !root.on-home && root.pc-active && root.active-kind != 47 && root.active-kind != 29 && root.active-kind != 31 && root.active-kind != 32 && root.active-kind != 30 && root.active-kind != 25 && root.active-kind != 33 && root.active-kind != 34 && root.active-kind != 43 && root.active-kind != 44 : PlayColumn {
                width: max(278px, (root.display-width - 56px) * 0.48);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                layer: root.pc-layer;
                dial-edited(i, delta) => { root.play-dial-edited(i, delta); }
                pad-pressed(i,down) => { root.pad-toggled(i,down); }
                layer-pressed => { root.f-clicked(1); }
                menu-pressed => { root.r1-presses += 1; }
                stick-moved(x,y) => { root.live-stick-x = x; root.live-stick-y = y; }
                hand-moved(i,value) => { if i == 0 {root.live-hand-l = value;} else {root.live-hand-r = value;} }
                dial-labels: root.pc-dial-labels; dial-values: root.pc-dial-values; dial-norms: root.pc-dial-norms; dial-knobs: root.pc-dial-knobs;
                knob2-extra: root.pc-knob2-extra;
                pad-labels: root.pc-pad-labels; pad-state: root.pc-pad-state;
                stick-x: root.pc-stick-x; stick-y: root.pc-stick-y; stick-label: root.pc-stick-label;
                hand-l: root.pc-hand-l; hand-r: root.pc-hand-r; hand-l-label: root.pc-hand-l-label; hand-r-label: root.pc-hand-r-label;
                line: root.pc-line; status: root.pc-status;
            }
            if !root.on-home && root.active-kind == 47 && root.rove-full && root.rove-screen-shown : Rectangle {
                width: parent.width - 36px; background: root.live-bg;
                Image { width: 100%; height: 100%; source: root.rove-screen; image-fit: contain; image-rendering: pixelated; }
                Rectangle {
                    x: parent.width - 70px; y: 6px; width: 62px; height: 28px; border-radius: 4px; border-width: 1px; border-color: root.live-ink.with-alpha(0.35);
                    Text { text: "EXIT"; color: root.live-ink; font-family: "JetBrains Mono"; font-size: 12px; horizontal-alignment: center; vertical-alignment: center; }
                }
                TouchArea { clicked => { root.rove-full = false; } }
            }
            if !root.on-home && root.active-kind == 47 && !(root.rove-full && root.rove-screen-shown) : RoveScreen {
                width: parent.width - 36px;
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                kicker: root.rove-kicker; title: root.rove-title; layer: root.rove-layer;
                trace-path: root.rove-trace-path; fill-path: root.rove-fill-path; dim-path: root.rove-dim-path; pads: root.live-pad-colors; fill-alpha: root.rove-fill-alpha; accent-path: root.rove-accent-path; leds: root.rove-leds; led-active: root.rove-led-active; tag-left: root.rove-tag-left; tag-right: root.rove-tag-right;
                dial-labels: root.rove-dial-labels; dial-values: root.rove-dial-values; dial-subs: root.rove-dial-subs; hint: root.hint-text; action: root.rove-action; dial-norms: root.rove-dial-norms; dial-focus: root.rove-dial-focus;
                footer: root.rove-footer; level: root.rove-level; level-text: root.rove-level-text;
                picture-height: root.rove-picture-height; tall: root.rove-tall; picture-width: root.rove-picture-width; split: root.rove-split; screen: root.rove-screen; screen-shown: root.rove-screen-shown; surface: root.rove-surface;
                dial-mod: root.rove-dial-mod; dial-mod-now: root.rove-dial-mod-now; mod-open: root.mod-open; mod-title: root.mod-title; mod-note: root.mod-note; mod-rows: root.mod-rows; mod-values: root.mod-values; mod-sel: root.mod-sel;
                dial-held(i) => { root.rove-dial-held(i); }
                mod-row-picked(i) => { root.mod-row-picked(i); }
                mod-row-edited(i, d) => { root.mod-row-edited(i, d); }
                mod-remove => { root.mod-remove(); }
                mod-close => { root.mod-close(); }
                surface-touched(x, y, p) => { root.surface-touched(x, y, p); }
                full-pressed => { root.rove-full = true; }
                action-pressed => { root.rove-action-pressed(); }
                dial-edited(i, delta) => { root.play-dial-edited(i, delta); }
                layer-pressed => { root.f-clicked(1); }
                menu-pressed => { root.r1-presses += 1; }
            }
            if !root.on-home && root.active-kind == 39 : ControllerPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                pad-name: root.ctl-name; connected: root.ctl-connected; map: root.ctl-map; learning: root.ctl-learning;
                buttons: root.ctl-buttons; axes: root.ctl-axes; status: root.ctl-status;
            }
            if !root.on-home && root.active-kind == 42 : AtlasPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent;
                caption: "ATLAS / META-SYNTH";
                name: root.atlas-name; category: root.atlas-category; description: root.atlas-description; index: root.atlas-index;
                macro-names: root.atlas-macro-names; macro-values: root.atlas-macro-values; macro-used: root.atlas-macro-used;
                morph: root.atlas-morph; states: root.atlas-states; morph-label: root.atlas-morph-label;
                spectrum-view: root.atlas-spectrum-view; spectrum: root.atlas-spectrum;
                scope-mid-x: root.atlas-scope-mid-x; scope-mid-y: root.atlas-scope-mid-y; scope-length: root.atlas-scope-length; scope-angle: root.atlas-scope-angle;
                voices: root.atlas-voices; load: root.atlas-load; depth: root.atlas-depth; status: root.atlas-status;
            }
            if !root.on-home && root.active-kind == 41 : GridPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent;
                caption: root.grid-caption; title: root.grid-title; cells: root.grid-cells; cols: root.grid-cols; col-x: root.grid-col-x; rows: root.grid-rows;
                highlight: root.grid-highlight; footer: root.grid-footer; meter: root.grid-meter;
            }
            if !root.on-home && root.active-kind == 40 : NornsPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                frame: root.norns-frame; title: root.norns-title; mode: root.norns-mode;
                status: root.norns-status; peak: root.norns-peak;
            }
            if !root.on-home && root.active-kind == 37 : TinkertonePanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                keys-held: root.tt-keys-held; window: root.tt-window; bass-layer: root.tt-bass-layer;
                bass-held: root.tt-bass-held; bass-sounding: root.tt-bass-sounding;
                preset: root.tt-preset; preset-tones: root.tt-preset-tones; vibrato: root.tt-vibrato; sustain: root.tt-sustain;
                rhythm: root.tt-rhythm; tempo: root.tt-tempo; playing: root.tt-playing; synchro: root.tt-synchro; fill: root.tt-fill;
                bass-mode: root.tt-bass-mode; line-rec: root.tt-line-rec; line: root.tt-line; line-pos: root.tt-line-pos; chord: root.tt-chord;
                step: root.tt-step; steps: root.tt-steps; steps-per-beat: root.tt-steps-per-beat; bar: root.tt-bar;
                drum-flash: root.tt-drum-flash; volume: root.tt-volume; accomp: root.tt-accomp; peak: root.tt-peak;
            }
            if !root.on-home && root.active-kind == 35 : OraclePanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                patch-name: root.oracle-patch-name; kind-label: root.oracle-kind-label; mode: root.oracle-mode;
                node-x: root.oracle-node-x; node-y: root.oracle-node-y; node-w: root.oracle-node-w; node-h: root.oracle-node-h;
                node-label: root.oracle-node-label; node-activity: root.oracle-node-activity; node-voice: root.oracle-node-voice;
                edge-mid-x: root.oracle-edge-mid-x; edge-mid-y: root.oracle-edge-mid-y; edge-length: root.oracle-edge-length; edge-angle: root.oracle-edge-angle;
                forward-edges: root.oracle-forward-edges;
                scope-mid-x: root.oracle-scope-mid-x; scope-mid-y: root.oracle-scope-mid-y; scope-length: root.oracle-scope-length; scope-angle: root.oracle-scope-angle;
                snaps: root.oracle-snaps; morph-on: root.oracle-morph-on; morph: root.oracle-morph;
                info: root.oracle-info; status: root.oracle-status; unstable: root.oracle-unstable;
                explain: root.oracle-explain; thinking: root.oracle-thinking; mic-level: root.oracle-mic-level;
            }
            if !root.on-home && root.active-kind == 36 : PulsarPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                genre: root.pulsar-genre; bpm: root.pulsar-bpm; slot: root.pulsar-slot; playing-slot: root.pulsar-playing-slot;
                slot-filled: root.pulsar-slot-filled; in-fill: root.pulsar-in-fill; bar: root.pulsar-bar; bars: root.pulsar-bars;
                pad-mode: root.pulsar-pad-mode; record: root.pulsar-record;
                lane-names: root.pulsar-lane-names; lane: root.pulsar-lane; lane-locked: root.pulsar-lane-locked;
                lane-muted: root.pulsar-lane-muted; lane-flash: root.pulsar-lane-flash;
                cell-vel: root.pulsar-cell-vel; cell-mark: root.pulsar-cell-mark; playhead: root.pulsar-playhead;
                cursor-lane: root.pulsar-cursor-lane; cursor-col: root.pulsar-cursor-col;
                swing: root.pulsar-swing; peak: root.pulsar-peak; status: root.pulsar-status;
            }
            if !root.on-home && root.active-kind == 34 : ForgePanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                play: root.pc-active;
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;selected:root.selected-row;more-above:root.more-above;more-below:root.more-below;
                wave:root.forge-wave;starts:root.forge-starts;ends:root.forge-ends;levels:root.forge-levels;labels:root.forge-labels;clip-name:root.forge-name;status:root.forge-status;mode:root.forge-mode;source:root.forge-source;chunk:root.forge-chunk;busy:root.forge-busy;recording:root.forge-recording;duration:root.forge-duration;
                action(x,y)=>{root.theme-wheel-picked(x,y);}
            }
            if !root.on-home && root.active-kind == 33 : VectorFilterPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                play: root.pc-active;
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;selected:root.selected-row;
                xyz:root.filter-xyz;wave:root.filter-wave;source:root.filter-source;mode:root.filter-mode;enabled:root.filter-enabled;
                pick(x,y)=>{root.theme-wheel-picked(x,y);}
            }
            if !root.on-home && root.active-kind == 32 : PortalPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;selected:root.selected-row;more-above:root.more-above;more-below:root.more-below;
                sources:root.portal-sources;targets:root.portal-targets;amounts:root.portal-amounts;levels:root.portal-levels;enabled:root.portal-enabled;cable:root.portal-cable;active:root.portal-active;status:root.portal-status;
                choose(x,y)=>{root.theme-wheel-picked(x,y);}
            }
            if !root.on-home && root.active-kind == 31 : CollectionPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                play: root.pc-active;
                width: parent.width - 36px;
                terrain: root.collection-terrain;
                visual-lines:root.collection-visual-lines;
                kind: root.collection-kind; paper: root.live-bg; ink: root.live-ink; accent: root.accent;
                names: root.row-names; values: root.row-values; selected: root.selected-row;
                more-above: root.more-above; more-below: root.more-below;
                status: root.collection-status; source: root.collection-source; hint: root.collection-hint;
                wave: root.collection-wave; spectrum: root.collection-spectrum; levels: root.collection-levels;
                pads: root.collection-pads; peak: root.collection-peak; rms: root.collection-rms;
                phase: root.collection-phase; duration: root.collection-duration; step: root.collection-step;
                recording: root.collection-recording; playing: root.collection-playing;
                controls: root.collection-controls;
                buffer: root.collection-buffer;
                tracks: root.collection-tracks;
                voice-phases: root.collection-voice-phases;
                notes: root.collection-notes;
                genes: root.collection-genes;
                library-files:root.collection-library-files;library-ids:root.collection-library-ids;library-selected:root.collection-library-selected;has-library:root.collection-has-library;library-previewing:root.collection-library-previewing;search(q)=>{root.library-search(q);}
                files: root.collection-files;
                source-names: root.collection-source-names;
                reference: root.collection-reference;
                instrument: root.collection-instrument;
                frozen: root.collection-frozen;
                alternate: root.collection-alternate;
                pad(i,down) => {root.pad-toggled(i,down);} xy(x,y) => {root.theme-wheel-picked(x,y);}
                title: root.active-app-name;
            }
            if !root.on-home && root.active-kind == 46 : StudioPanel {
                width:max(306px,(root.display-width - 56px)*0.52);ink:root.live-ink;accent:root.accent;
                kind:root.studio-kind;title:root.studio-title;subtitle:root.studio-subtitle;detail:root.studio-detail;
                pad(i,down)=>{root.screen-touched(down?3002:3003,i);}
                labels:root.studio-labels;values:root.studio-values;levels:root.studio-levels;wave:root.studio-wave;points:root.studio-points;progress:root.studio-progress;peak:root.studio-peak;
            }
            // (No side panel beside a plain menu: the list takes the whole screen.)
            // --- Plaits: real engine-selection dots + real
            // mode-switching analyzer -- same content
            // slint_plaits_live.rs has on its own. ---
            if !root.on-home && root.active-kind == 1 : VerticalLayout {
                padding-bottom: 8px;
                spacing: 6px;
                InstrumentHeading {
                    caption: "MACRO OSCILLATOR / BANK " + (root.plaits-engine-bank + 1);
                    title: root.plaits-engine-name;
                    ink: root.live-ink;
                    accent: root.plaits-bank-colors[root.plaits-engine-bank];
                }
                HorizontalLayout {
                    height: 40px;
                    spacing: 5px;
                    for model in [0, 1, 2, 3, 4, 5, 6, 7] : Rectangle {
                        border-radius:8px;
                        border-width: 1px;
                        border-color: root.plaits-bank-colors[root.plaits-engine-bank].with-alpha(model == root.plaits-engine-led ? 1 : 0.2);
                        background: model == root.plaits-engine-led ? root.plaits-bank-colors[root.plaits-engine-bank] : transparent;
                        Text {
                            text: model + 1;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            color: model == root.plaits-engine-led ? root.live-bg : root.live-ink.with-alpha(0.72);
                        }
                    }
                }
                InstrumentLabel { text: root.plaits-analyzer-name + " / LIVE OUTPUT"; ink: root.live-ink; }
                ScopeSurface {
                    ink: root.live-ink;
                    accent: root.accent;
                    vertical-stretch: 1;

                    if root.plaits-analyzer-kind == 0 : HorizontalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        spacing: 2px;
                        for level in root.plaits-spectrum : Rectangle {
                            horizontal-stretch: 1;
                            Rectangle {
                                y: parent.height - self.height;
                                width: 100%;
                                height: level * parent.height;
                                background: root.accent;
                            }
                        }
                    }

                    if root.plaits-analyzer-kind == 1 : Rectangle {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        Rectangle {
                            y: parent.height / 2;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.12);
                        }
                        SignalTrace {
                            width: 100%; height: 100%;
                            stroke-width: 3px;
                            round-caps: true;
                            mid-x: root.plaits-waveform-mid-x;
                            mid-y: root.plaits-waveform-mid-y;
                            lengths: root.plaits-waveform-length;
                            angles: root.plaits-waveform-angle;
                            trace: root.accent;
                        }
                    }

                    if root.plaits-analyzer-kind == 2 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        spacing: 14px;
                        for row in [{ label: "Peak", level: root.plaits-peak-level }, { label: "RMS", level: root.plaits-rms-level }] : VerticalLayout {
                            height: 40px;
                            spacing: 4px;
                            Rectangle {
                                height: 20px;
                                border-width: 1px;
                                border-color: root.live-ink.with-alpha(0.15);
                                Rectangle {
                                    x: 0px; y: 0px;
                                    width: parent.width * row.level;
                                    height: 100%;
                                    background: root.accent;
                                }
                            }
                            Text {
                                text: row.label;
                                color: root.live-ink.with-alpha(0.72);
                                font-family: "JetBrains Mono";
                                font-size: 12px;
                            }
                        }
                    }

                    if root.plaits-analyzer-kind == 3 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: root.plaits-pitch-name;
                            color: root.accent;
                            font-family: "Space Grotesk";
                            font-weight: 700;
                            font-size: 36px;
                        }
                        Text {
                            horizontal-alignment: center;
                            text: "(autocorrelation)";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }
                }
            }

            // --- Analyzer: the same real mode-switching panel as
            // Plaits, no engine dots. ---
            if !root.on-home && root.active-kind == 3 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "SIGNAL / ANALYSIS";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.analyzer-name;
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 22px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    // the trace is laid out for a fixed canvas; clip so
                    // it can never draw past the panel
                    clip: true;

                    if root.analyzer-kind == 0 : HorizontalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        spacing: 2px;
                        for level in root.analyzer-spectrum : Rectangle {
                            horizontal-stretch: 1;
                            Rectangle {
                                y: parent.height - self.height;
                                width: 100%;
                                height: level * parent.height;
                                background: root.accent;
                            }
                        }
                    }

                    if root.analyzer-kind == 1 : Rectangle {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        Rectangle {
                            y: parent.height / 2;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.12);
                        }
                        for i in root.analyzer-waveform-mid-x.length : VectorSegment {
                        center-x: root.analyzer-waveform-mid-x[i] * 1px;
                        center-y: root.analyzer-waveform-mid-y[i] * 1px;
                        delta-x: root.analyzer-waveform-length[i] * cos(root.analyzer-waveform-angle[i] * 1deg);
                        delta-y: root.analyzer-waveform-length[i] * sin(root.analyzer-waveform-angle[i] * 1deg);
                        trace: root.accent; line-width: 2px;
                    }
                    }

                    if root.analyzer-kind == 2 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: "Spectrogram";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                        Text {
                            horizontal-alignment: center;
                            text: "(not rendered live -- see Spectrum)";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }

                    if root.analyzer-kind == 3 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        spacing: 14px;
                        for row in [{ label: "Peak", level: root.analyzer-peak-level }, { label: "RMS", level: root.analyzer-rms-level }] : VerticalLayout {
                            height: 30px;
                            spacing: 4px;
                            Rectangle {
                                height: 20px;
                                border-width: 1px;
                                border-color: root.live-ink.with-alpha(0.15);
                                Rectangle {
                                    x: 0px; y: 0px;
                                    width: parent.width * row.level;
                                    height: 100%;
                                    background: root.accent;
                                }
                            }
                            Text {
                                text: row.label;
                                color: root.live-ink.with-alpha(0.72);
                                font-family: "JetBrains Mono";
                                font-size: 12px;
                            }
                        }
                    }

                    if root.analyzer-kind == 4 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: root.analyzer-pitch-name;
                            color: root.accent;
                            font-family: "Space Grotesk";
                            font-weight: 700;
                            font-size: 36px;
                        }
                        Text {
                            horizontal-alignment: center;
                            text: "(autocorrelation)";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }
                }

                }
            }

            // --- Voltage: the real 2x2 Oscillators/Filter/Amp
            // Envelope/LFO panel grid -- each a bar-plot sketch of
            // the actual curve `draw_*_panel` computes from the
            // current knobs (see `VoltageApp::voltage_panels`). ---
            if !root.on-home && root.active-kind == 2 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: root.voltage-preset != "" ? root.voltage-preset : "SUBTRACTIVE / VOICE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 10px;
                // Explicit equal widths on all 4 boxes (matching the
                // PANEL_W the Rust side assumes when it lays out each
                // curve's segments) instead of GridLayout's own
                // column auto-sizing -- that sized each column by its
                // widest child (the "Amp Envelope"/"Oscillators"
                // labels are wider text than "Filter"/"LFO"), so the
                // left column ended up wider than the right one while
                // every curve still assumed the same fixed width,
                // overflowing the narrower Filter/LFO boxes.
                HorizontalLayout {
                    spacing: 10px;
                    Rectangle {
                        width: 138px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.12);
                        VerticalLayout {
                            padding: 4px;
                            Text { text: "Oscillators"; color: root.accent; font-family: "JetBrains Mono"; font-size:14px; }
                            Rectangle {
                                vertical-stretch: 1;
                                for i in root.voltage-oscillator-mid-x.length : VectorSegment {
                        center-x: root.voltage-oscillator-mid-x[i] * 1px;
                        center-y: root.voltage-oscillator-mid-y[i] * 1px;
                        delta-x: root.voltage-oscillator-length[i] * cos(root.voltage-oscillator-angle[i] * 1deg);
                        delta-y: root.voltage-oscillator-length[i] * sin(root.voltage-oscillator-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                            }
                        }
                    }
                    Rectangle {
                        width: 138px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.12);
                        VerticalLayout {
                            padding: 4px;
                            Text { text: "Filter"; color: root.accent; font-family: "JetBrains Mono"; font-size:14px; }
                            Rectangle {
                                vertical-stretch: 1;
                                for i in root.voltage-filter-mid-x.length : VectorSegment {
                        center-x: root.voltage-filter-mid-x[i] * 1px;
                        center-y: root.voltage-filter-mid-y[i] * 1px;
                        delta-x: root.voltage-filter-length[i] * cos(root.voltage-filter-angle[i] * 1deg);
                        delta-y: root.voltage-filter-length[i] * sin(root.voltage-filter-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                                Rectangle {
                                    x: root.voltage-filter-cutoff-frac * parent.width;
                                    y: 0px; width: 1px; height: 100%;
                                    background: rgba(255, 80, 80, 0.7);
                                }
                                if root.voltage-filter-has-swept : Rectangle {
                                    x: root.voltage-filter-swept-frac * parent.width;
                                    y: 0px; width: 1px; height: 100%;
                                    background: rgba(220, 180, 30, 0.7);
                                }
                            }
                        }
                    }
                }
                HorizontalLayout {
                    spacing: 10px;
                    Rectangle {
                        width: 138px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.12);
                        VerticalLayout {
                            padding: 4px;
                            Text { text: "Amp Envelope"; color: root.accent; font-family: "JetBrains Mono"; font-size:14px; }
                            Rectangle {
                                vertical-stretch: 1;
                                for i in root.voltage-amp-env-mid-x.length : VectorSegment {
                        center-x: root.voltage-amp-env-mid-x[i] * 1px;
                        center-y: root.voltage-amp-env-mid-y[i] * 1px;
                        delta-x: root.voltage-amp-env-length[i] * cos(root.voltage-amp-env-angle[i] * 1deg);
                        delta-y: root.voltage-amp-env-length[i] * sin(root.voltage-amp-env-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                            }
                        }
                    }
                    Rectangle {
                        width: 138px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.12);
                        VerticalLayout {
                            padding: 4px;
                            Text { text: "LFO"; color: root.accent; font-family: "JetBrains Mono"; font-size:14px; }
                            Rectangle {
                                vertical-stretch: 1;
                                for i in root.voltage-lfo-mid-x.length : VectorSegment {
                        center-x: root.voltage-lfo-mid-x[i] * 1px;
                        center-y: root.voltage-lfo-mid-y[i] * 1px;
                        delta-x: root.voltage-lfo-length[i] * cos(root.voltage-lfo-angle[i] * 1deg);
                        delta-y: root.voltage-lfo-length[i] * sin(root.voltage-lfo-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                            }
                        }
                    }
                }

                }
            }

            // --- Cascade: the real FM operator-routing graph. ---
            if !root.on-home && root.active-kind == 4 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "FM / OPERATOR ROUTING";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 8px;
                Text {
                    text: "ALGORITHM: " + root.cascade-algorithm-name;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    // Connections, drawn first so operator boxes sit
                    // on top of the lines feeding them -- real straight
                    // segments between true box centers (computed in
                    // Rust, see `cascade_connection_lines`).
                    for i in root.cascade-connection-mid-x.length : VectorSegment {
                        center-x: root.cascade-connection-mid-x[i] * 1px;
                        center-y: root.cascade-connection-mid-y[i] * 1px;
                        delta-x: root.cascade-connection-length[i] * cos(root.cascade-connection-angle[i] * 1deg);
                        delta-y: root.cascade-connection-length[i] * sin(root.cascade-connection-angle[i] * 1deg);
                        trace: rgba(60, 140, 200, 0.6); line-width: 2px;
                    }
                    for op in [0, 1, 2, 3, 4, 5] : Rectangle {
                        property <bool> carrier: op < root.cascade-carriers.length && root.cascade-carriers[op];
                        // Serpentine layout -- 0,1,2 left-to-right on
                        // top, 5,4,3 left-to-right on bottom -- so a
                        // consecutive-index chain (the common case)
                        // always connects adjacent boxes instead of
                        // jumping diagonally across the grid. Must
                        // match `cascade_op_center` in app.rs exactly.
                        property <int> op-col: op < 3 ? mod(op, 3) : 5 - op;
                        x: 20px + self.op-col * 90px;
                        y: 10px + floor(op / 3) * 60px;
                        width: 70px; height: 26px;
                        border-radius: 4px;
                        background: self.carrier ? root.accent.with-alpha(0.18) : rgba(60, 140, 200, 0.12);
                        border-width: 1px;
                        border-color: self.carrier ? root.accent : rgba(60, 140, 200, 0.4);
                        // A real lit LED per carrier -- the same way
                        // the physical module's own carrier-output
                        // indicators work, not just a text label.
                        Rectangle {
                            x: 6px; y: parent.height / 2 - 3px;
                            width: 6px; height: 6px;
                            border-radius: 3px;
                            background: parent.carrier ? root.accent : root.live-ink.with-alpha(0.08);
                        }
                        Text {
                            text: "Op" + (op + 1) + (op == root.cascade-feedback-op ? " FB" : "");
                            color: parent.carrier ? root.accent : rgba(140, 190, 230, 0.9);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            width: 100%; height: 100%;
                        }
                    }
                }

                }
            }

            // --- Anemone/Madness: the real orbiting-dots clock face --
            // outer trigger-reference dots on a fixed ring, inner
            // note dots each at their own live-drifting angle. ---
            if !root.on-home && root.active-kind == 5 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "GENERATIVE / GEOMETRY";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.shape-running ? "running" : "stopped";
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    property <length> cx: self.width / 2;
                    property <length> cy: self.height / 2;
                    property <length> radius: min(self.width, self.height) / 2 - 14px;
                    Rectangle {
                        x: parent.cx - parent.radius; y: parent.cy - parent.radius;
                        width: parent.radius * 2; height: parent.radius * 2;
                        border-radius: parent.radius;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                    }
                    // The connecting web between consecutive inner
                    // dots -- Anemone's own spiral (innermost to
                    // outermost), Madness's closed ring. Drawn under
                    // the dots themselves.
                    for i in root.shape-inner-line-length.length : VectorSegment {
                        center-x: parent.cx + root.shape-inner-line-mid-x[i] * parent.radius;
                        center-y: parent.cy + root.shape-inner-line-mid-y[i] * parent.radius;
                        delta-x: root.shape-inner-line-length[i] * parent.radius / 1px * cos(root.shape-inner-line-angle[i] * 1deg);
                        delta-y: root.shape-inner-line-length[i] * parent.radius / 1px * sin(root.shape-inner-line-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.55); line-width: 1.5px;
                    }
                    for i in root.shape-outer-flash-active.length : VectorSegment {
                        visible: root.shape-outer-flash-active[i];
                        center-x: parent.cx + cos(root.shape-outer-flash-angle[i] * 1deg) * parent.radius / 2;
                        center-y: parent.cy + sin(root.shape-outer-flash-angle[i] * 1deg) * parent.radius / 2;
                        delta-x: parent.radius / 1px * cos(root.shape-outer-flash-angle[i] * 1deg);
                        delta-y: parent.radius / 1px * sin(root.shape-outer-flash-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.7); line-width: 2px;
                    }
                    // Denser patterns (more inner dots -- Anemone now
                    // allows up to 32, Harmony-Bloom-style, instead of
                    // the original 16) shrink every dot a step so a
                    // fully-populated shape reads as a woven web
                    // instead of a smear of overlapping circles.
                    property <bool> dense: root.shape-inner-x.length > 16;
                    for i in [0, 1, 2, 3, 4, 5, 6, 7] : Rectangle {
                        property <bool> valid: i < root.shape-outer-x.length;
                        property <length> dd: (self.valid && root.shape-outer-lit[i]) ? (parent.dense ? 11px : 14px) : (parent.dense ? 7px : 9px);
                        visible: self.valid;
                        x: parent.cx + (self.valid ? root.shape-outer-x[i] : 0) * parent.radius - self.dd / 2;
                        y: parent.cy + (self.valid ? root.shape-outer-y[i] : 0) * parent.radius - self.dd / 2;
                        width: self.dd; height: self.dd;
                        border-radius: self.dd / 2;
                        background: !self.valid ? transparent : (!root.shape-outer-active[i] ? root.live-ink.with-alpha(0.08) : root.shape-outer-lit[i] ? root.accent : root.accent.with-alpha(0.4));
                    }
                    for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31] : Rectangle {
                        property <bool> valid: i < root.shape-inner-x.length;
                        property <length> dd: (self.valid && root.shape-inner-lit[i]) ? (parent.dense ? 8px : 12px) : (parent.dense ? 4px : 7px);
                        visible: self.valid;
                        x: parent.cx + (self.valid ? root.shape-inner-x[i] : 0) * parent.radius - self.dd / 2;
                        y: parent.cy + (self.valid ? root.shape-inner-y[i] : 0) * parent.radius - self.dd / 2;
                        width: self.dd; height: self.dd;
                        border-radius: self.dd / 2;
                        background: !self.valid ? transparent : root.shape-inner-lit[i] ? root.accent : root.accent.with-alpha(0.45);
                    }
                }

                }
            }

            // --- Nebula: the real gravity-well particle arena. ---
            if !root.on-home && root.active-kind == 6 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "PARTICLES / GRAVITY";
                ink: root.live-ink; accent: root.accent;
                Rectangle {
                property <length> cx: self.width / 2;
                property <length> cy: self.height / 2;
                property <length> radius: min(self.width, self.height) / 2 - 14px;
                    Rectangle { x: parent.cx - parent.radius; y: parent.cy; width: 2 * parent.radius; height: 1px; background: root.live-ink.with-alpha(0.08); }
                    Rectangle { x: parent.cx; y: parent.cy - parent.radius; width: 1px; height: 2 * parent.radius; background: root.live-ink.with-alpha(0.08); }

                Rectangle {
                    x: parent.cx - parent.radius; y: parent.cy - parent.radius;
                    width: parent.radius * 2; height: parent.radius * 2;
                    border-radius: parent.radius;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                }
                for i in [0, 1, 2] : Rectangle {
                    property <bool> valid: i < root.nebula-well-x.length;
                    property <length> dd: (self.valid && root.nebula-well-lit[i]) ? 18px : 13px;
                    visible: self.valid;
                    x: parent.cx + (self.valid ? root.nebula-well-x[i] : 0) * parent.radius - self.dd / 2;
                    y: parent.cy + (self.valid ? root.nebula-well-y[i] : 0) * parent.radius - self.dd / 2;
                    width: self.dd; height: self.dd;
                    border-radius: self.dd / 2;
                    border-width: self.valid && root.nebula-well-lit[i] ? 3px : 2px;
                    border-color: !self.valid ? transparent : (!root.nebula-well-active[i] ? root.live-ink.with-alpha(0.1) : root.nebula-well-lit[i] ? #00ff88 : #0088cc);
                }
                for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] : Rectangle {
                    property <bool> valid: i < root.nebula-particle-x.length;
                    visible: self.valid;
                    x: parent.cx + (self.valid ? root.nebula-particle-x[i] : 0) * parent.radius - 5px;
                    y: parent.cy + (self.valid ? root.nebula-particle-y[i] : 0) * parent.radius - 5px;
                    width:10px;height:10px;
                    border-radius:5px;
                    background: !self.valid ? transparent : root.accent.with-alpha(0.35 + 0.65 * root.nebula-particle-brightness[i]);
                }

                }
            }

            // --- Tape: 4 real track lanes + playhead. ---
            if !root.on-home && root.active-kind == 7 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "RECORDER / FOUR TRACK";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 12px;
                padding-top: 8px;
                for t in [0, 1, 2, 3] : Rectangle {
                    property <bool> valid: t < root.tape-track-status.length;
                    property <int> kind: self.valid ? root.tape-track-kind[t] : 0;
                    height: 42px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.12);
                    background: self.kind == 2 ? rgba(180, 30, 30, 0.25) : self.kind == 1 ? root.accent.with-alpha(0.15) : root.live-ink.with-alpha(0.03);
                    Text { x: 8px; y: 5px; text: "0" + (t + 1); color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                    if self.kind != 0 : Rectangle {
                        x: root.tape-playhead-frac * (parent.width - 2px);
                        y: 0px; width: 2px; height: 100%;
                        background: root.accent;
                    }
                    Text {
                        text: parent.valid ? root.tape-track-status[t] : "";
                        color: root.accent;
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                        vertical-alignment: center;
                        horizontal-alignment: center;
                        width: 100%; height: 100%;
                    }
                }

                }
            }

            // --- Pam's: the real CV monitor scope. ---
            if !root.on-home && root.active-kind == 8 : VerticalLayout {
                padding-bottom: 8px;
                spacing: 8px;
                InstrumentHeading {
                    caption: "CLOCK / MODULATION";
                    title: "CHANNEL " + (root.pams-channel-index < 9 ? "0" : "") + (root.pams-channel-index + 1);
                    ink: root.live-ink; accent: root.accent;
                }
                HorizontalLayout {
                    height: 24px; spacing: 4px;
                    for channel in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] : Rectangle {
                        background: channel == root.pams-channel-index ? root.accent : root.accent.with-alpha(0.07);
                        Text {
                            text: channel + 1; horizontal-alignment: center;
                            vertical-alignment: center; font-size: 12px;
                            color: channel == root.pams-channel-index ? root.live-bg : root.accent.with-alpha(0.72);
                        }
                    }
                }
                InstrumentLabel { text: "BIPOLAR CV / CHANNEL HISTORY"; ink: root.live-ink; }
                ScopeSurface {
                    ink: root.live-ink; accent: root.accent;
                    vertical-stretch: 1;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: rgba(255, 255, 255, 0.1);
                    }
                    HorizontalLayout {
                        x: 0px; y: 0px; width: 100%; height: 100%;
                        spacing: 0px;
                        for v in root.pams-history : Rectangle {
                            horizontal-stretch: 1;
                            property <length> mag: (v >= 0 ? v : -v) * (parent.height / 2);
                            Rectangle {
                                y: v >= 0 ? parent.height / 2 - mag : parent.height / 2;
                                width: 100%; height: mag;
                                background: root.accent.with-alpha(0.75);
                            }
                        }
                    }
                }
                Text {
                    text: "value: " + Math.round(root.pams-value * 100) / 100;
                    color: rgba(255, 255, 255, 0.4);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
            }

            // --- Singularity: the real chaotic orbiting point. ---
            if !root.on-home && root.active-kind == 9 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "CHAOS / ORBIT";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 8px;
                Text {
                    text: "chaos: " + Math.round(root.orbit-value * 10000) / 10000;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    property <length> cx: self.width / 2;
                    property <length> cy: self.height / 2;
                    property <length> radius: min(self.width, self.height) / 2 - 14px;
                    Rectangle { x: parent.cx - parent.radius; y: parent.cy; width: 2 * parent.radius; height: 1px; background: root.live-ink.with-alpha(0.08); }
                    Rectangle { x: parent.cx; y: parent.cy - parent.radius; width: 1px; height: 2 * parent.radius; background: root.live-ink.with-alpha(0.08); }

                    Rectangle {
                        x: parent.cx - parent.radius; y: parent.cy - parent.radius;
                        width: parent.radius * 2; height: parent.radius * 2;
                        border-radius: parent.radius;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                    }
                    Rectangle {
                        x: parent.cx + root.orbit-x * parent.radius - 7px;
                        y: parent.cy + root.orbit-y * parent.radius - 7px;
                        width: 14px; height: 14px;
                        border-radius: 7px;
                        background: root.accent;
                    }
                }

                }
            }

            // --- Prism: the real tap-time/rate map. ---
            if !root.on-home && root.active-kind == 10 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "DELAY / TAP DISTRIBUTION";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 8px;
                padding-top: 0px;
                Rectangle {
                    vertical-stretch: 1;
                    Rectangle {
                        y: parent.height - 1px;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.15);
                    }
                    for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] : Rectangle {
                        property <bool> valid: i < root.prism-tick-x.length;
                        visible: self.valid;
                        x: (self.valid ? root.prism-tick-x[i] : 0) * (parent.width - 4px);
                        width: 3px;
                        property <length> h: (self.valid ? root.prism-tick-height[i] : 0) * parent.height;
                        y: parent.height - self.h;
                        height: self.h;
                        background: root.accent.with-alpha(0.4 + 0.6 * (self.valid ? root.prism-tick-height[i] : 0));
                    }
                }
                Text {
                    text: root.prism-caption;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }

                }
            }

            // --- Nautilus: the real 8-channel gate LEDs. ---
            if !root.on-home && root.active-kind == 11 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "DELAY / EIGHT LINES";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.nautilus-delay-mode-name + " / " + root.nautilus-feedback-mode-name + (root.nautilus-frozen ? "  (frozen)" : "");
                    color: root.nautilus-mode-colors[root.nautilus-delay-mode-index];
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 15px;
                    wrap: word-wrap;
                    width: 260px;
                }
                Text {
                    text: "chroma: " + root.nautilus-chroma-name;
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "DELAY LINES";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 130px;
                    for i in root.nautilus-line-level.length : Rectangle {
                        Text {
                            x: 6px; y: 4px; text: i + 1;
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono"; font-size: 12px;
                        }

                        property <bool> active: i < root.nautilus-line-active.length && root.nautilus-line-active[i];
                        property <bool> pulse: i < root.nautilus-line-pulse.length && root.nautilus-line-pulse[i];
                        property <float> lvl: root.nautilus-line-level[i];
                        x: mod(i, 4) * (parent.width / 4);
                        y: floor(i / 4) * (parent.height / 2);
                        width: parent.width / 4 - 6px;
                        height: parent.height / 2 - 6px;
                        border-radius: 4px;
                        opacity: self.active ? 1.0 : 0.3;
                        background: root.nautilus-mode-colors[root.nautilus-delay-mode-index].with-alpha(0.15 + min(1.0, self.lvl) * 0.65);
                        border-width: self.pulse ? 2px : 1px;
                        border-color: self.pulse ? #ffffff : root.live-ink.with-alpha(0.15);
                        animate background { duration: 60ms; }
                    }
                }
                Rectangle { height: 2px; }
                Text { text: "feedback " + Math.round(root.nautilus-feedback-amount * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }

                }
            }

            // --- Sequencer: pattern bank + (Song mode) arrangement
            // strip, above whichever 4x4 grid is live -- the real
            // step grid normally, or the Pad Perform bank while that
            // mode's on (see `sequencer-pad-perform`). ---
            if !root.on-home && root.active-kind == 12 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "PATTERN / PERFORMANCE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 3px;
                    height: 14px;
                    for p in root.sequencer-num-patterns : Rectangle {
                        border-radius: 2px;
                        background: p == root.sequencer-current-pattern ? root.accent : root.live-ink.with-alpha(0.12);
                        Text {
                            text: p + 1;
                            color: p == root.sequencer-current-pattern ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            width: 100%; height: 100%;
                        }
                    }
                }
                if root.sequencer-song-mode : HorizontalLayout {
                    spacing: 3px;
                    height: 20px;
                    for pat[i] in root.sequencer-song-slot-pattern : Rectangle {
                        property <bool> in-range: i < root.sequencer-song-length;
                        property <bool> playing: i == root.sequencer-song-pos;
                        visible: self.in-range;
                        border-radius: 2px;
                        background: self.playing ? root.accent : root.live-ink.with-alpha(0.08);
                        border-width: self.playing ? 0px : 1px;
                        border-color: root.live-ink.with-alpha(0.15);
                        Text {
                            text: (pat + 1) + "x" + (i < root.sequencer-song-slot-repeats.length ? root.sequencer-song-slot-repeats[i] : 1);
                            color: parent.playing ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            width: 100%; height: 100%;
                        }
                    }
                }
                Text {
                    text: root.sequencer-header;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    wrap: word-wrap;
                }
                if !root.sequencer-pad-perform : Rectangle {
                    vertical-stretch: 1;
                    for label[i] in root.sequencer-step-label : Rectangle {
                        property <bool> active: i < root.sequencer-step-active.length && root.sequencer-step-active[i];
                        property <bool> trimmed: i < root.sequencer-step-trimmed.length && root.sequencer-step-trimmed[i];
                        property <bool> playhead: i < root.sequencer-step-playhead.length && root.sequencer-step-playhead[i];
                        property <bool> focused: i < root.sequencer-step-focused.length && root.sequencer-step-focused[i];
                        x: mod(i, 4) * (parent.width / 4);
                        y: floor(i / 4) * (parent.height / 4);
                        width: parent.width / 4 - 5px;
                        height: parent.height / 4 - 5px;
                        border-radius: 3px;
                        opacity: self.trimmed ? 0.35 : 1.0;
                        background: self.active ? root.accent.with-alpha(self.playhead ? 1.0 : 0.55) : root.live-ink.with-alpha(0.06);
                        border-width: self.focused ? 2px : 1px;
                        border-color: self.focused ? #ffffff : (self.playhead ? root.accent : root.live-ink.with-alpha(0.15));
                        Text {
                            text: label;
                            color: parent.active ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: right;
                            vertical-alignment: top;
                            x: 0px; y: 2px;
                            width: parent.width - 4px; height: 100%;
                        }
                    }
                }
                if root.sequencer-pad-perform : Rectangle {
                    vertical-stretch: 1;
                    for loaded[i] in root.sequencer-pad-loaded : Rectangle {
                        property <bool> focused: i == root.sequencer-last-touched-pad;
                        x: mod(i, 4) * (parent.width / 4);
                        y: floor(i / 4) * (parent.height / 4);
                        width: parent.width / 4 - 5px;
                        height: parent.height / 4 - 5px;
                        border-radius: 3px;
                        background: loaded ? root.accent.with-alpha(0.55) : root.live-ink.with-alpha(0.06);
                        border-width: self.focused ? 2px : 1px;
                        border-color: self.focused ? #ffffff : root.live-ink.with-alpha(0.15);
                        Text {
                            text: i + 1;
                            color: loaded ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: right;
                            vertical-alignment: top;
                            x: 0px; y: 2px;
                            width: parent.width - 4px; height: 100%;
                        }
                    }
                }

                }
            }

            // --- Clouds: real playback-mode indicator dots (one per
            // mode, current one lit in its own color) + the real
            // granular output's scrolling monitor. ---
            if !root.on-home && root.active-kind == 13 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "GRANULAR / CLOUD";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "MODE";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                HorizontalLayout {
                    spacing: 10px;
                    height: 22px;
                    for m in [0, 1, 2, 3] : Rectangle {
                        width: 20px; height: 20px;
                        border-radius: 10px;
                        background: m == root.clouds-mode ? root.clouds-mode-colors[m] : root.live-ink.with-alpha(0.14);
                        animate background { duration: 60ms; }
                    }
                }
                Text {
                    text: root.clouds-mode-name + (root.clouds-frozen ? "  (frozen)" : "");
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 28px;
                    wrap: word-wrap;
                    width: parent.width;
                }
                Rectangle { height: 6px; }
                Text {
                    text: "OUTPUT";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.12);
                    }
                    for i in root.clouds-waveform-mid-x.length : VectorSegment {
                        center-x: root.clouds-waveform-mid-x[i] * 1px;
                        center-y: root.clouds-waveform-mid-y[i] * 1px;
                        delta-x: root.clouds-waveform-length[i] * cos(root.clouds-waveform-angle[i] * 1deg);
                        delta-y: root.clouds-waveform-length[i] * sin(root.clouds-waveform-angle[i] * 1deg);
                        trace: root.clouds-frozen ? #2090C8 : root.accent; line-width: 2px;
                    }
                }

                }
            }

            // --- Beads: the real grain cloud -- a scrolling capture-
            // buffer snapshot with each currently active grain
            // plotted at its real read position, glowing by its real
            // envelope amplitude. ---
            if !root.on-home && root.active-kind == 14 : VerticalLayout {
                padding-bottom: 8px;
                spacing: 6px;
                InstrumentHeading {
                    caption: "TEXTURE SYNTHESIZER";
                    title: root.beads-delay-mode ? "DELAY" : root.beads-mode-name;
                    ink: root.live-ink; accent: root.accent;
                }
                InstrumentLabel {
                    text: (root.beads-frozen ? "FROZEN" : "CAPTURING") + " / " + root.beads-grain-x.length + " ACTIVE GRAINS";
                    ink: root.live-ink;
                }
                ScopeSurface {
                    ink: root.live-ink;
                    accent: root.accent;
                    vertical-stretch: 1;
                    border-width: 1px;
                    border-color: rgba(255, 255, 255, 0.1);
                    border-radius: 12px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.12);
                    }
                    // The buffer waveform, as a real connected curve.
                    SignalTrace {
                        width: 100%; height: 100%;
                        source-height: 150;
                        mid-x: root.beads-waveform-mid-x;
                        mid-y: root.beads-waveform-mid-y;
                        lengths: root.beads-waveform-length;
                        angles: root.beads-waveform-angle;
                        trace: root.accent.with-alpha(0.7);
                    }
                    // Each active grain, scattered along the buffer
                    // at its real read position, glowing by its real
                    // envelope amplitude.
                    for i in root.beads-grain-x.length : Rectangle {
                        property <float> b: root.beads-grain-brightness[i];
                        x: 8px + root.beads-grain-x[i] * (parent.width - 16px) - self.width / 2;
                        y: parent.height * (0.8 - self.b * 0.6) - self.height / 2;
                        width: 5px + self.b * 9px;
                        height: self.width;
                        border-radius: self.width / 2;
                        background: root.accent.with-alpha(0.25 + self.b * 0.75);

                    }
                }
                InstrumentLabel { text: "X  BUFFER POSITION / Y  ENVELOPE"; ink: root.live-ink; }
            }

            // --- Umbra: real category badge + clip LED + an
            // oscilloscope of the actual processed output (works the
            // same regardless of which of the 24 algorithms is
            // active) + this algorithm's real per-slot parameter
            // meters. ---
            if !root.on-home && root.active-kind == 15 : VerticalLayout {
                padding-bottom: 8px;
                spacing: 6px;
                Text {
                    text: "MULTI EFFECT / CATEGORY";
                    color: root.live-ink.with-alpha(0.7);
                    font-family: "JetBrains Mono";
                    font-size: 13px;
                    letter-spacing: 0.5px;
                }
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Rectangle {
                        width: 10px; height: 10px;
                        y: 3px;
                        border-radius: 5px;
                        background: root.black-hole-category-colors[root.black-hole-category-index];
                    }
                    Text {
                        text: root.black-hole-category-name;
                        color: root.black-hole-category-colors[root.black-hole-category-index];
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 13px;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Rectangle {
                        width: 10px; height: 10px;
                        y: 3px;
                        border-radius: 5px;
                        background: root.black-hole-clip ? #FF4D4D : rgba(255, 255, 255, 0.12);
                    }
                    Text {
                        text: "CLIP";
                        color: root.black-hole-clip ? #FF4D4D : rgba(255, 255, 255, 0.3);
                        font-family: "JetBrains Mono";
                        font-size: 13px;
                    }
                }
                Text {
                    text: root.black-hole-algorithm-name;
                    color: root.black-hole-category-colors[root.black-hole-category-index];
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 28px;
                    overflow: elide;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "OUTPUT";
                    color: root.live-ink.with-alpha(0.7);
                    font-family: "JetBrains Mono";
                    font-size: 13px;
                    letter-spacing: 0.5px;
                }
                ScopeSurface {
                    ink: root.live-ink;
                    accent: root.accent;
                    height: 90px;
                    border-width: 1px;
                    border-color: rgba(255, 255, 255, 0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: rgba(255, 255, 255, 0.12);
                    }
                    SignalTrace {
                        width: 100%; height: 100%;
                        source-height: 110;
                        mid-x: root.black-hole-waveform-mid-x;
                        mid-y: root.black-hole-waveform-mid-y;
                        lengths: root.black-hole-waveform-length;
                        angles: root.black-hole-waveform-angle;
                        trace: root.accent.with-alpha(0.7);
                    }
                }
                Rectangle { height: 4px; }
                Text {
                    text: "PARAMETERS";
                    color: root.live-ink.with-alpha(0.7);
                    font-family: "JetBrains Mono";
                    font-size: 13px;
                    letter-spacing: 0.5px;
                }
                HorizontalLayout {
                    spacing: 10px;
                    for i in [0, 1, 2] : ValueTrack {
                        label: i < root.black-hole-param-labels.length ? root.black-hole-param-labels[i] : "";
                        value: i < root.black-hole-param-values.length ? root.black-hole-param-values[i] : 0;
                        ink: root.live-ink;
                        accent: i < root.black-hole-param-bold.length && root.black-hole-param-bold[i] ? #e59df2 : root.accent;
                    }
                }
            }

            // --- Queen of Pentacles: the real chaotic-map trajectory
            // + live CV/Gate/Delta output state. ---
            if !root.on-home && root.active-kind == 16 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "CHAOS / GATE + CV";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "MAP";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Text {
                    text: root.qop-map-name + "  r=" + Math.round(root.qop-r * 1000) / 1000 + (root.qop-frozen ? "  (frozen)" : "");
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 20px;
                    wrap: word-wrap;
                    width: 260px;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "TRAJECTORY";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 110px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height * (1.0 - root.qop-threshold);
                        width: 100%; height: 1px;
                        background: rgba(255, 80, 80, 0.4);
                    }
                    for i in root.qop-trajectory-mid-x.length : VectorSegment {
                        center-x: root.qop-trajectory-mid-x[i] * 1px;
                        center-y: root.qop-trajectory-mid-y[i] * 1px;
                        delta-x: root.qop-trajectory-length[i] * cos(root.qop-trajectory-angle[i] * 1deg);
                        delta-y: root.qop-trajectory-length[i] * sin(root.qop-trajectory-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.8); line-width: 2px;
                    }
                }
                Rectangle { height: 4px; }
                HorizontalLayout {
                    spacing: 14px;
                    height: 40px;
                    Rectangle {
                        width: 14px; height: 14px;
                        y: 4px;
                        border-radius: 7px;
                        background: root.qop-gate ? root.accent : root.live-ink.with-alpha(0.12);
                    }
                    VerticalLayout {
                        Text { text: root.qop-gate-mode-name; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                        Text { text: "CV " + Math.round(root.qop-cv * 100) + "%  smooth " + Math.round(root.qop-smooth-cv * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                        Text { text: "delta " + Math.round(root.qop-delta * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                    }
                }

                }
            }

            // --- Natural Gate: two mirrored channel panels, each a
            // real envelope trace (the same value simultaneously
            // driving the VCA and the lowpass brightness) + a hit LED.
            if !root.on-home && root.active-kind == 17 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "DYNAMICS / DUAL ENVELOPE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "ENVELOPES";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                HorizontalLayout {
                    spacing: 10px;
                    vertical-stretch: 1;
                    VerticalLayout {
                        spacing: 4px;
                        HorizontalLayout {
                            spacing: 6px;
                            height: 16px;
                            Text { text: "CH1"; color: root.accent; font-family: "JetBrains Mono"; font-weight: 700; font-size: 12px; }
                            Rectangle { horizontal-stretch: 1; }
                            Rectangle {
                                width: 8px; height: 8px; y: 2px;
                                border-radius: 4px;
                                background: root.ng-ch1-hit ? root.accent : root.live-ink.with-alpha(0.12);
                            }
                        }
                        Rectangle {
                            vertical-stretch: 1;
                            border-width: 1px;
                            border-color: root.live-ink.with-alpha(0.1);
                            border-radius: 4px;
                            background: root.accent.with-alpha(root.ng-ch1-open * 0.12);
                            for i in root.ng-ch1-trace-mid-x.length : VectorSegment {
                        center-x: root.ng-ch1-trace-mid-x[i] * 1px;
                        center-y: root.ng-ch1-trace-mid-y[i] * 1px;
                        delta-x: root.ng-ch1-trace-length[i] * cos(root.ng-ch1-trace-angle[i] * 1deg);
                        delta-y: root.ng-ch1-trace-length[i] * sin(root.ng-ch1-trace-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.8); line-width: 2px;
                    }
                        }
                        Text { text: "open " + Math.round(root.ng-ch1-open * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                    }
                    VerticalLayout {
                        spacing: 4px;
                        HorizontalLayout {
                            spacing: 6px;
                            height: 16px;
                            Text { text: "CH2"; color: root.accent; font-family: "JetBrains Mono"; font-weight: 700; font-size: 12px; }
                            Rectangle { horizontal-stretch: 1; }
                            Rectangle {
                                width: 8px; height: 8px; y: 2px;
                                border-radius: 4px;
                                background: root.ng-ch2-hit ? root.accent : root.live-ink.with-alpha(0.12);
                            }
                        }
                        Rectangle {
                            vertical-stretch: 1;
                            border-width: 1px;
                            border-color: root.live-ink.with-alpha(0.1);
                            border-radius: 4px;
                            background: root.accent.with-alpha(root.ng-ch2-open * 0.12);
                            for i in root.ng-ch2-trace-mid-x.length : VectorSegment {
                        center-x: root.ng-ch2-trace-mid-x[i] * 1px;
                        center-y: root.ng-ch2-trace-mid-y[i] * 1px;
                        delta-x: root.ng-ch2-trace-length[i] * cos(root.ng-ch2-trace-angle[i] * 1deg);
                        delta-y: root.ng-ch2-trace-length[i] * sin(root.ng-ch2-trace-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.8); line-width: 2px;
                    }
                        }
                        Text { text: "open " + Math.round(root.ng-ch2-open * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                    }
                }

                }
            }

            // --- Turing Machine: the real 16-bit shift register as a
            // 4x4 grid, plus the real Locks-derived keep-probability
            // and lock-side state. ---
            if !root.on-home && root.active-kind == 18 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "RANDOM / SHIFT REGISTER";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "REGISTER";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 14px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 176px;
                    for i in root.tm-bits.length : Rectangle {
                        Text {
                            x: 6px; y: 4px; text: i + 1;
                            color: parent.lit ? root.live-bg : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono"; font-size: 14px;
                        }

                        property <bool> active: i < root.tm-active-len;
                        property <bool> lit: i < root.tm-bits.length && root.tm-bits[i];
                        property <bool> write-here: i == root.tm-write-index;
                        x: mod(i, 4) * (parent.width / 4);
                        y: floor(i / 4) * (parent.height / 4);
                        width: parent.width / 4 - 5px;
                        height: parent.height / 4 - 5px;
                        border-radius: 8px;
                        opacity: self.active ? 1.0 : 0.25;
                        background: self.lit ? root.accent.with-alpha(0.85) : root.live-ink.with-alpha(0.07);
                        border-width: self.write-here ? 2px : 1px;
                        border-color: self.write-here ? #ffffff : root.live-ink.with-alpha(0.15);
                        animate background { duration: 60ms; }
                    }
                }
                Rectangle { height: 2px; }
                HorizontalLayout {
                    spacing: 10px;
                    height: 14px;
                    Rectangle {
                        width: 10px; height: 10px; y: 2px;
                        border-radius: 5px;
                        background: root.tm-pulse ? root.accent : root.live-ink.with-alpha(0.12);
                    }
                    Text { text: "pulse"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 14px; }
                    Text { text: "cv " + Math.round(root.tm-cv * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 14px; }
                    Rectangle { horizontal-stretch: 1; }
                    Text {
                        text: root.tm-double-locked ? "dbl lock" : (root.tm-inverted-feedback ? "locking" : "");
                        color: root.tm-double-locked ? #FFA040 : root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 14px;
                    }
                }
                Rectangle {
                    height: 8px;
                    border-radius: 8px;
                    background: root.live-ink.with-alpha(0.1);
                    Rectangle {
                        x: 0px; y: 0px;
                        width: parent.width * root.tm-keep-probability;
                        height: 100%;
                        border-radius: 8px;
                        background: root.tm-inverted-feedback ? #FFA040 : root.accent;
                        animate width { duration: 80ms; }
                    }
                }
                Text { text: "keep probability " + Math.round(root.tm-keep-probability * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 14px; }

                }
            }

            // --- Rainmaker: the real 16-tap timing map -- each tap
            // positioned by its true GRID+GROOVE-adjusted delay time,
            // height/brightness from its real level, color from its
            // real pan, muted taps greyed rather than hidden. ---
            if !root.on-home && root.active-kind == 19 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "RHYTHMIC / TAP MAP";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.rm-grid-label + "  --  " + root.rm-groove-name + " " + Math.round(root.rm-groove-amount * 100) + "%";
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 16px;
                    wrap: word-wrap;
                    width: 260px;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "TAP MAP";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    // Beat-boundary gridlines.
                    for b in [1, 2, 3, 4, 5, 6, 7] : Rectangle {
                        property <float> frac: b / max(1.0, root.rm-beats-spanned);
                        visible: self.frac <= 1.0;
                        x: self.frac * parent.width;
                        width: 1px; height: 100%;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    Rectangle {
                        y: parent.height - 1px;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.15);
                    }
                    for i in root.rm-tap-time.length : Rectangle {
                        property <float> lvl: root.rm-tap-level[i];
                        property <float> pan: root.rm-tap-pan[i];
                        property <bool> muted: root.rm-tap-muted[i];
                        x: root.rm-tap-time[i] * (parent.width - 6px);
                        width: 6px;
                        height: max(3px, self.lvl * (parent.height - 6px));
                        y: parent.height - self.height;
                        border-radius: 2px;
                        opacity: self.muted ? 0.25 : 1.0;
                        background: self.pan < -0.15 ? #4090E0.with-alpha(0.5 + self.lvl * 0.5) : self.pan > 0.15 ? root.accent.with-alpha(0.5 + self.lvl * 0.5) : root.live-ink.with-alpha(0.6 + self.lvl * 0.4);
                        animate height { duration: 80ms; }
                    }
                }

                }
            }

            // --- StarLab: real texture/mode badges + a moving LFO
            // phase indicator + a real oscilloscope of the processed
            // output + a real tank-energy meter. ---
            if !root.on-home && root.active-kind == 20 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "REVERB / TEXTURE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Rectangle {
                        width: 10px; height: 10px; y: 3px;
                        border-radius: 5px;
                        background: root.starlab-texture-colors[root.starlab-texture-index];
                    }
                    Text {
                        text: root.starlab-texture-name + (root.starlab-karplus ? "  (Karplus)" : "") + (root.starlab-infinite ? "  \u{221E}" : "");
                        color: root.starlab-texture-colors[root.starlab-texture-index];
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 12px;
                    }
                }
                Rectangle {
                    height: 100px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.12);
                    }
                    for i in root.starlab-waveform-mid-x.length : VectorSegment {
                        center-x: root.starlab-waveform-mid-x[i] * 1px;
                        center-y: root.starlab-waveform-mid-y[i] * 1px;
                        delta-x: root.starlab-waveform-length[i] * cos(root.starlab-waveform-angle[i] * 1deg);
                        delta-y: root.starlab-waveform-length[i] * sin(root.starlab-waveform-angle[i] * 1deg);
                        trace: root.starlab-texture-colors[root.starlab-texture-index].with-alpha(0.8); line-width: 2px;
                    }
                    // Real LFO phase, as a dot sweeping the top edge.
                    Rectangle {
                        x: root.starlab-lfo-phase * (parent.width - 8px);
                        y: -3px;
                        width: 8px; height: 8px;
                        border-radius: 4px;
                        background: #FFA040;
                    }
                }
                Rectangle { height: 2px; }
                Text { text: "TANK ENERGY"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; letter-spacing: 0.5px; }
                Rectangle {
                    height: 8px;
                    border-radius: 4px;
                    background: root.live-ink.with-alpha(0.1);
                    Rectangle {
                        x: 0px; y: 0px;
                        width: parent.width * root.starlab-tank-energy;
                        height: 100%;
                        border-radius: 4px;
                        background: root.starlab-texture-colors[root.starlab-texture-index];
                        animate width { duration: 120ms; }
                    }
                }

                }
            }

            // --- Warps: real carrier/modulator/output traces
            // overlaid (so how two signals combine into a third is
            // visible at a glance), or a real 12-band vocoder meter
            // when that algorithm slot is engaged. ---
            if !root.on-home && root.active-kind == 21 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "MODULATION / CROSSOVER";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.warps-algorithm-name + (root.warps-osc-enabled ? "  (osc: " + root.warps-osc-waveform-name + ")" : "") + (root.warps-vocoder-frozen ? "  frozen" : "");
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 16px;
                    wrap: word-wrap;
                    width: 260px;
                }
                Rectangle { height: 4px; }
                if !root.warps-is-vocoder : VerticalLayout {
                    spacing: 3px;
                    Text { text: "CARRIER / MODULATOR / OUTPUT"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; letter-spacing: 0.5px; }
                    Rectangle {
                        vertical-stretch: 1;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                        border-radius: 4px;
                        Rectangle {
                            y: parent.height / 2;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.1);
                        }
                        for i in root.warps-carrier-mid-x.length : VectorSegment {
                        center-x: root.warps-carrier-mid-x[i] * 1px;
                        center-y: root.warps-carrier-mid-y[i] * 1px;
                        delta-x: root.warps-carrier-length[i] * cos(root.warps-carrier-angle[i] * 1deg);
                        delta-y: root.warps-carrier-length[i] * sin(root.warps-carrier-angle[i] * 1deg);
                        trace: #4090E0.with-alpha(0.55); line-width: 2px;
                    }
                        for i in root.warps-modulator-mid-x.length : VectorSegment {
                        center-x: root.warps-modulator-mid-x[i] * 1px;
                        center-y: root.warps-modulator-mid-y[i] * 1px;
                        delta-x: root.warps-modulator-length[i] * cos(root.warps-modulator-angle[i] * 1deg);
                        delta-y: root.warps-modulator-length[i] * sin(root.warps-modulator-angle[i] * 1deg);
                        trace: #FFA040.with-alpha(0.55); line-width: 2px;
                    }
                        for i in root.warps-output-mid-x.length : VectorSegment {
                        center-x: root.warps-output-mid-x[i] * 1px;
                        center-y: root.warps-output-mid-y[i] * 1px;
                        delta-x: root.warps-output-length[i] * cos(root.warps-output-angle[i] * 1deg);
                        delta-y: root.warps-output-length[i] * sin(root.warps-output-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                    }
                }
                if root.warps-is-vocoder : VerticalLayout {
                    spacing: 3px;
                    Text { text: "VOCODER BANDS"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; letter-spacing: 0.5px; }
                    HorizontalLayout {
                        vertical-stretch: 1;
                        spacing: 3px;
                        for i in root.warps-vocoder-bands.length : Rectangle {
                            horizontal-stretch: 1;
                            Rectangle {
                                y: parent.height - self.height;
                                width: 100%;
                                height: max(2px, min(1.0, root.warps-vocoder-bands[i]) * parent.height);
                                border-radius: 2px;
                                background: root.accent.with-alpha(0.5 + min(1.0, root.warps-vocoder-bands[i]) * 0.5);
                                animate height { duration: 60ms; }
                            }
                        }
                    }
                }

                }
            }

            // --- Mixer: the console board, one strip per app. ---
            if !root.on-home && root.active-kind == 22 : MixerBoard {
                width: parent.width - 36px;
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                names: root.mixer-names; faders: root.mixer-fader; lives: root.mixer-live; dbs: root.mixer-dbs;
                muted: root.mixer-muted; solo: root.mixer-solo; armed: root.mixer-armed; studio-recording: root.mixer-studio-recording; selected: root.mixer-selected;
                master: root.mixer-master / 1.5; master-db: root.mixer-master-db;
                touched(c, d, a) => { root.mixer-touched(c, d, a); }
            }

            // --- CV Out: real per-channel output levels (manual
            // offset + external modulation), as a compact 8x4 grid --
            // the same value actually sent as a MIDI CC. ---
            if !root.on-home && root.active-kind == 23 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "CONTROL / MIDI OUTPUT";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "MIDI CHANNEL " + root.cv-out-midi-channel;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-weight: 700;
                    font-size: 12px;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "32 OUTPUTS";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    for i in root.cv-out-levels.length : Rectangle {
                        property <float> lvl: root.cv-out-levels[i];
                        x: mod(i, 8) * (parent.width / 8);
                        y: floor(i / 8) * (parent.height / 4);
                        width: parent.width / 8 - 4px;
                        height: parent.height / 4 - 4px;
                        border-radius: 3px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                        background: root.accent.with-alpha(0.12 + self.lvl * 0.75);
                        animate background { duration: 60ms; }
                        Text {
                            text: i + 1;
                            color: parent.lvl > 0.5 ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            width: 100%; height: 100%;
                        }
                    }
                }

                }
            }

            // --- Magnito: the real hysteresis-loop XY trace (input
            // vs. output across the tape-saturation follower) plus
            // real tape-character meters. ---
            if !root.on-home && root.active-kind == 24 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "TAPE / SATURATION";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 4px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Text {
                        text: "HYSTERESIS LOOP";
                        color: root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                        letter-spacing: 0.5px;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Text {
                        text: root.magnito-unlimited ? "UNLIMITED" : "bias " + Math.round(root.magnito-bias * 100) + "%";
                        color: root.magnito-unlimited ? #FF4D4D : root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                    }
                }
                HorizontalLayout {
                    alignment: center;
                    Rectangle {
                        width: 108px; height: 108px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                        border-radius: 4px;
                        // Reference diagonal -- what a perfectly clean,
                        // uncolored signal would trace.
                        VectorSegment {
                            center-x: parent.width / 2; center-y: parent.height / 2;
                            delta-x: parent.width / 1px - 4; delta-y: -parent.height / 1px + 4;
                            trace: root.live-ink.with-alpha(0.16); line-width: 1px;
                        }
                        for i in root.magnito-loop-mid-x.length : VectorSegment {
                        center-x: root.magnito-loop-mid-x[i] * (108px / 132);
                        center-y: root.magnito-loop-mid-y[i] * (108px / 132);
                        delta-x: root.magnito-loop-length[i] * (108.0 / 132.0) * cos(root.magnito-loop-angle[i] * 1deg);
                        delta-y: root.magnito-loop-length[i] * (108.0 / 132.0) * sin(root.magnito-loop-angle[i] * 1deg);
                        trace: root.magnito-unlimited ? #FF4D4D.with-alpha(0.8) : root.accent.with-alpha(0.8); line-width: 2px;
                    }
                    }
                }
                Rectangle { height: 2px; }
                Text {
                    text: "WOW / FLUTTER";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 46px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    for i in root.magnito-wobble-mid-x.length : VectorSegment {
                        center-x: root.magnito-wobble-mid-x[i] * 1px;
                        center-y: root.magnito-wobble-mid-y[i] * 1px;
                        delta-x: root.magnito-wobble-length[i] * cos(root.magnito-wobble-angle[i] * 1deg);
                        delta-y: root.magnito-wobble-length[i] * sin(root.magnito-wobble-angle[i] * 1deg);
                        trace: #FFA040.with-alpha(0.7); line-width: 2px;
                    }
                }
                Rectangle { height: 4px; }
                HorizontalLayout {
                    spacing: 10px;
                    height: 24px;
                    for m in [
                        { label: "WOW/FL", value: root.magnito-wow-flutter-depth },
                        { label: "HISS", value: root.magnito-hiss-level },
                        { label: "WEAR", value: root.magnito-wear },
                        { label: "OUT", value: root.magnito-output-peak },
                    ] : VerticalLayout {
                        spacing: 2px;
                        Rectangle {
                            height: 6px;
                            border-radius: 3px;
                            background: root.live-ink.with-alpha(0.1);
                            Rectangle {
                                x: 0px; y: 0px;
                                width: parent.width * min(1.0, m.value);
                                height: 100%;
                                border-radius: 3px;
                                background: root.accent.with-alpha(0.75);
                                animate width { duration: 80ms; }
                            }
                        }
                        Text {
                            text: m.label;
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }
                    Rectangle {
                        width: 10px; height: 10px; y: 2px;
                        border-radius: 5px;
                        background: root.magnito-dropout ? #FF4D4D : root.live-ink.with-alpha(0.12);
                    }
                }

                }
            }

            // --- Settings: the real accent/background color wheel
            // (hue + saturation picked directly off it; brightness
            // stays a plain browsed row, like every other Settings
            // value) -- see `ThemeExtra`. ---
            if !root.on-home && root.active-kind == 25 : SettingsPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;groups:root.row-is-group;selected:root.selected-row;above:root.more-above;below:root.more-below;
                section:root.settings-section;detail:root.settings-detail;value:root.settings-value;help:root.settings-help;
                output:root.settings-output;input:root.settings-input;count:root.settings-count;
                marker-x:root.theme-marker-x;marker-y:root.theme-marker-y;editing-bg:root.theme-editing-bg;hex:root.theme-hex;
                accent-swatch:root.theme-accent-swatch;bg-swatch:root.theme-bg-swatch;
                pick(x,y)=>{root.theme-wheel-picked(x,y);}
            }

            // --- Tonestack: the real post-chain output waveform +
            // level/gate telemetry (see `TonestackExtra`). ---
            if !root.on-home && root.active-kind == 26 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "TONE / SIGNAL CHAIN";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Text {
                        text: root.tonestack-voicing-name;
                        color: root.accent;
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 12px;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Rectangle {
                        width: 10px; height: 10px; y: 3px;
                        border-radius: 5px;
                        background: root.tonestack-gate-closed ? #FF4D4D : root.live-ink.with-alpha(0.12);
                    }
                    Text {
                        text: root.tonestack-gate-closed ? "GATED" : "open";
                        color: root.tonestack-gate-closed ? #FF4D4D : root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                    }
                }
                Rectangle {
                    height: 90px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    for i in root.tonestack-waveform-mid-x.length : VectorSegment {
                        center-x: root.tonestack-waveform-mid-x[i] * 1px;
                        center-y: root.tonestack-waveform-mid-y[i] * 1px;
                        delta-x: root.tonestack-waveform-length[i] * cos(root.tonestack-waveform-angle[i] * 1deg);
                        delta-y: root.tonestack-waveform-length[i] * sin(root.tonestack-waveform-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.85); line-width: 2px;
                    }
                }
                Rectangle { height: 2px; }
                Text {
                    text: "OUTPUT";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 8px;
                    border-radius: 4px;
                    background: root.live-ink.with-alpha(0.1);
                    Rectangle {
                        x: 0px; y: 0px;
                        width: parent.width * min(1.0, root.tonestack-output-peak);
                        height: 100%;
                        border-radius: 4px;
                        background: root.tonestack-output-peak > 0.95 ? #FF4D4D : root.accent;
                        animate width { duration: 60ms; }
                    }
                }

                }
            }

            // --- Sample Drum: the real per-channel output waveform
            // + slice position (see `SampleDrumExtra`). ---
            if !root.on-home && root.active-kind == 27 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "SAMPLE / SLICE ENGINE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Text {
                        text: "CH" + (root.sample-drum-channel + 1);
                        color: root.accent;
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 12px;
                    }
                    Text {
                        text: root.sample-drum-sample-name;
                        color: root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                        vertical-alignment: center;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Text {
                        text: "slice " + (root.sample-drum-step-index + 1) + "/" + root.sample-drum-num-slices;
                        color: root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                    }
                }
                Rectangle {
                    height: 88px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    for i in root.sample-drum-waveform-mid-x.length : VectorSegment {
                        center-x: root.sample-drum-waveform-mid-x[i] * 1px;
                        center-y: root.sample-drum-waveform-mid-y[i] * 1px;
                        delta-x: root.sample-drum-waveform-length[i] * cos(root.sample-drum-waveform-angle[i] * 1deg);
                        delta-y: root.sample-drum-waveform-length[i] * sin(root.sample-drum-waveform-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.85); line-width: 2px;
                    }
                }
                Text {
                    text: "SOURCE / SLICE BOUNDARIES";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }

                // The source sample with its slice cut points marked
                // -- "designate when the cuts are going to be,
                // visually" (see `SampleDrumExtra::slice_bounds`).
                // The slice the next trigger will fire is highlighted.
                Rectangle {
                    height: 60px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    clip: true;
                    if root.sample-drum-slice-lowers.length > root.sample-drum-step-index && root.sample-drum-step-index >= 0 : Rectangle {
                        x: root.sample-drum-slice-lowers[root.sample-drum-step-index] * parent.width;
                        width: (root.sample-drum-slice-uppers[root.sample-drum-step-index] - root.sample-drum-slice-lowers[root.sample-drum-step-index]) * parent.width;
                        height: 100%;
                        background: root.accent.with-alpha(0.18);
                    }
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    for peak[i] in root.sample-drum-source-waveform : Rectangle {
                        x: i * (parent.width / root.sample-drum-source-waveform.length);
                        y: parent.height / 2 - (peak * parent.height / 2);
                        width: (parent.width / root.sample-drum-source-waveform.length) + 1px;
                        height: peak * parent.height;
                        background: root.live-ink.with-alpha(0.55);
                    }
                    for lower[i] in root.sample-drum-slice-lowers : Rectangle {
                        x: lower * parent.width;
                        width: 1px;
                        height: 100%;
                        background: root.accent.with-alpha(0.7);
                    }
                }
                Text {
                    text: "PAD 1 / CH1  ·  PAD 2 / CH2";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }

                }
            }

            // --- Visualizer: the real analyzer readout, or one of
            // the two audio-reactive pixel-art scenes (see
            // `VisualizerExtra`). ---
            if !root.on-home && root.active-kind == 28 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "SIGNAL / VISUALIZER";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Text {
                        text: root.visualizer-scene-kind == 0 ? root.visualizer-mode-name : root.visualizer-scene-name;
                        color: root.accent;
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 12px;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Rectangle {
                        width: 8px; height: 8px; y: 4px;
                        border-radius: 4px;
                        background: root.visualizer-monitor-on ? root.accent : root.live-ink.with-alpha(0.15);
                    }
                    Text {
                        text: root.visualizer-monitor-on ? "MON" : "muted";
                        color: root.visualizer-monitor-on ? root.accent : root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                    }
                }
                Rectangle {
                    height: 130px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    clip: true;

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 0 : HorizontalLayout {
                        x: 4px; y: 4px;
                        width: parent.width - 8px; height: parent.height - 8px;
                        spacing: 2px;
                        for level in root.visualizer-spectrum : Rectangle {
                            horizontal-stretch: 1;
                            Rectangle {
                                y: parent.height - self.height;
                                width: 100%;
                                height: max(level, 0.01) * parent.height;
                                background: root.accent;
                            }
                        }
                    }

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 1 : Rectangle {
                        Rectangle {
                            y: parent.height / 2;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.08);
                        }
                        for i in root.visualizer-waveform-mid-x.length : VectorSegment {
                        center-x: root.visualizer-waveform-mid-x[i] * 1px;
                        center-y: root.visualizer-waveform-mid-y[i] * 1px;
                        delta-x: root.visualizer-waveform-length[i] * cos(root.visualizer-waveform-angle[i] * 1deg);
                        delta-y: root.visualizer-waveform-length[i] * sin(root.visualizer-waveform-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.85); line-width: 2px;
                    }
                    }

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 3 : VerticalLayout {
                        x: 10px; y: 10px;
                        width: parent.width - 20px; height: parent.height - 20px;
                        spacing: 14px;
                        for row in [{ label: "PEAK", level: root.visualizer-peak-level }, { label: "RMS", level: root.visualizer-rms-level }] : VerticalLayout {
                            spacing: 4px;
                            Text {
                                text: row.label;
                                color: root.live-ink.with-alpha(0.72);
                                font-family: "JetBrains Mono";
                                font-size: 12px;
                            }
                            Rectangle {
                                height: 16px;
                                border-width: 1px;
                                border-color: root.live-ink.with-alpha(0.15);
                                Rectangle {
                                    x: 0px; y: 0px;
                                    width: parent.width * row.level;
                                    height: 100%;
                                    background: root.accent;
                                }
                            }
                        }
                    }

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 4 : VerticalLayout {
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: root.visualizer-pitch-name;
                            color: root.accent;
                            font-family: "JetBrains Mono";
                            font-weight: 700;
                            font-size: 28px;
                        }
                    }

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 2 : VerticalLayout {
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: "(spectrogram not rendered here)";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }

                    // Boxer -- bobs on bass energy, jabs both gloves
                    // outward on a beat hit.
                    if root.visualizer-scene-kind == 1 : Rectangle {
                        x: 0px; y: 0px; width: 100%; height: 100%;
                        property <length> bob: root.visualizer-bass-level * 6px;
                        property <length> punch: root.visualizer-beat-pulse * 26px;
                        Rectangle {
                            y: parent.height - 10px;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.1);
                        }
                        Rectangle {
                            x: parent.width / 2 - 16px; y: parent.height - 44px - parent.bob;
                            width: 32px; height: 36px;
                            background: root.accent;
                            border-radius: 4px;
                        }
                        Rectangle {
                            x: parent.width / 2 - 9px; y: parent.height - 62px - parent.bob;
                            width: 18px; height: 18px;
                            background: root.accent;
                            border-radius: 4px;
                        }
                        Rectangle {
                            x: parent.width / 2 - 26px - parent.punch; y: parent.height - 48px - parent.bob;
                            width: 14px; height: 14px;
                            background: white;
                            border-radius: 7px;
                        }
                        Rectangle {
                            x: parent.width / 2 + 12px + parent.punch; y: parent.height - 48px - parent.bob;
                            width: 14px; height: 14px;
                            background: white;
                            border-radius: 7px;
                        }
                    }

                    // Car -- drives left to right on a loop, hops on
                    // a beat, headlight brightens with treble energy.
                    if root.visualizer-scene-kind == 2 : Rectangle {
                        x: 0px; y: 0px; width: 100%; height: 100%;
                        property <length> car-x-px: root.visualizer-car-x * (parent.width - 70px);
                        property <length> car-y: parent.height - 42px - root.visualizer-beat-pulse * 8px;
                        Rectangle {
                            y: parent.height - 10px;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.1);
                        }
                        Rectangle {
                            x: parent.car-x-px; y: parent.car-y;
                            width: 70px; height: 18px;
                            background: root.accent;
                            border-radius: 6px;
                        }
                        Rectangle {
                            x: parent.car-x-px + 14px; y: parent.car-y - 9px;
                            width: 40px; height: 10px;
                            background: root.accent;
                            border-radius: 4px;
                        }
                        Rectangle {
                            x: parent.car-x-px + 64px; y: parent.car-y + 5px;
                            width: 6px; height: 6px;
                            background: white;
                            opacity: 0.35 + root.visualizer-treble-level * 0.65;
                            border-radius: 3px;
                        }
                    }

                    // Cat -- a maneki-neko DJ: head/ears nod on the
                    // beat, its raised paw swings side to side with
                    // every beat onset, boombox shows a tiny live
                    // spectrum readout.
                    if root.visualizer-scene-kind == 3 : Rectangle {
                        x: 0px; y: 0px; width: 100%; height: 100%;
                        property <length> bob: root.visualizer-beat-pulse * 5px;
                        property <length> paw-x: parent.width / 2 - 40px + (root.visualizer-cat-paw-left ? -1 : 1) * root.visualizer-beat-pulse * 14px;
                        Rectangle {
                            y: parent.height - 10px;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.1);
                        }
                        // Body + head.
                        Rectangle {
                            x: parent.width / 2 - 26px; y: parent.height - 66px;
                            width: 52px; height: 50px;
                            background: white;
                            border-radius: 4px;
                        }
                        Rectangle {
                            x: parent.width / 2 - 22px; y: parent.height - 100px - parent.bob;
                            width: 44px; height: 38px;
                            background: white;
                            border-radius: 4px;
                        }
                        // Headphones.
                        for ear_x[i] in [parent.width / 2 - 30px, parent.width / 2 + 12px] : Rectangle {
                            x: ear_x; y: parent.height - 108px - parent.bob;
                            width: 18px; height: 18px;
                            background: black;
                            border-radius: 9px;
                            Rectangle {
                                x: 3px; y: 3px; width: 12px; height: 12px;
                                background: #cc1a10;
                                border-radius: 6px;
                            }
                        }
                        // Eyes + bell/collar.
                        for eye_x in [parent.width / 2 - 12px, parent.width / 2 + 6px] : Rectangle {
                            x: eye_x; y: parent.height - 84px - parent.bob;
                            width: 5px; height: 7px;
                            background: black;
                        }
                        Rectangle {
                            x: parent.width / 2 - 26px; y: parent.height - 56px;
                            width: 52px; height: 5px;
                            background: #cc1a10;
                        }
                        Rectangle {
                            x: parent.width / 2 - 5px; y: parent.height - 54px;
                            width: 9px; height: 9px;
                            background: #d6ae3a;
                            border-radius: 4px;
                        }
                        // Raised, swinging paw.
                        Rectangle {
                            x: parent.paw-x; y: parent.height - 108px - parent.bob;
                            width: 11px; height: 22px;
                            background: white;
                            border-radius: 2px;
                            Rectangle {
                                width: 100%; height: 5px;
                                background: #cc1a10;
                            }
                        }
                        // Boombox + tiny spectrum readout.
                        Rectangle {
                            x: parent.width / 2 - 40px; y: parent.height - 34px;
                            width: 80px; height: 24px;
                            background: #0a140a;
                            border-radius: 3px;
                        }
                        HorizontalLayout {
                            x: parent.width / 2 - 38px; y: parent.height - 46px;
                            width: 76px; height: 12px;
                            spacing: 2px;
                            for level in root.visualizer-spectrum : Rectangle {
                                horizontal-stretch: 1;
                                Rectangle {
                                    y: parent.height - self.height;
                                    width: 100%;
                                    height: max(level, 0.05) * parent.height;
                                    background: root.accent;
                                }
                            }
                        }
                    }
                }

                }
            }

            // --- Retro: the NES's own real rendered frame (see
            // `RetroExtra`) -- a plain image, not redrawn shapes, since
            // an emulated game's video is a real pixel buffer already,
            // not something worth re-describing as vector primitives.
            // Two entirely separate variants, not one panel that just
            // resizes -- "totally full screen" means no `InstrumentPanel`
            // chrome (its own caption row/border/padding) at all while
            // playing, not just a bigger box within it.
            if !root.on-home && root.active-kind == 30 && root.retro-menu-visible : RetroPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;selected:root.selected-row;
                console:root.retro-console-name;consoles:root.retro-consoles;rom:root.retro-rom-name;loaded:root.retro-loaded-name;count:root.retro-rom-count;
                status:root.retro-status;running:root.retro-running;frame:root.retro-frame;has-frame:root.retro-has-frame;
                action(x,y)=>{root.theme-wheel-picked(x,y);}
            }

            // Full-screen: no panel border, no caption, no padding --
            // just the game filling the entire 640x360 screen, edge to
            // edge, with the title/breadcrumb/bottom-bar chrome above
            // also collapsed via `hide-chrome`.
            if !root.on-home && root.active-kind == 30 && !root.retro-menu-visible : Rectangle {
                background: black;
                Image {
                    source: root.retro-frame;
                    image-fit: contain;
                    width: 100%; height: 100%;
                }
            }

            if !root.on-home && root.active-kind == 45 : ChopPanel {
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                view:root.ch-view;pad:root.ch-pad;bank:root.ch-bank;banks:root.ch-banks;count:root.ch-count;
                filename:root.ch-filename;status:root.ch-status;names:root.ch-names;loaded:root.ch-loaded;heads:root.ch-heads;
                zoom-wave:root.ch-zoom-wave;wave-zoom:root.ch-wave-zoom;wave-start:root.ch-wave-start;source-seconds:root.ch-source-seconds;
                wave:root.ch-wave;markers:root.ch-markers;seconds:root.ch-seconds;
                previewing:root.ch-previewing;preview-head:root.ch-preview-head;
                ending:root.ch-ending;queued-pad:root.ch-queued-pad;sync:root.ch-sync;fit-samples:root.ch-fit-samples;grid:root.ch-grid;sample-beats:root.ch-sample-beats;backing-beats:root.ch-backing-beats;beat-position:root.ch-beat-position;
                library-files:root.ch-library-files;library-ids:root.ch-library-ids;library-selected:root.ch-library-selected;erase:root.ch-erase;loaded-backing:root.ch-loaded-backing;backing-name:root.ch-backing-name;search(q)=>{root.library-search(q);}
                beat:root.ch-beat;bpm:root.ch-bpm;beat-pattern:root.ch-beat-pattern;
                armed:root.ch-armed;recording:root.ch-recording;looping:root.ch-looping;loop-head:root.ch-loop-head;
                rows:root.ch-rows;values:root.ch-values;selected:root.ch-selected;
                action(x,y)=>{root.screen-touched(x,y);}
            }

            if !root.on-home && root.active-kind == 44 : Rev2Panel {
                program: root.r2-program; source: root.r2-source; status: root.r2-status;
                sections: root.r2-sections; section: root.r2-section; layer: root.r2-layer;
                page: root.r2-page; pages: root.r2-pages; sequence-page: root.r2-sequence-page; velocity-track: root.r2-velocity-track; selected: root.r2-selected;
                labels: root.r2-labels; values: root.r2-values; norms: root.r2-norms;
                keys: root.r2-keys; dirty: root.r2-dirty; comparing: root.r2-comparing; peak: root.r2-peak;
                action(x,y) => { root.screen-touched(x,y); }
            }

            // A Kids app: its own picture, the whole screen.
            if !root.on-home && root.active-kind == 43 && root.active-app-name == "Wisp" : BebotPanel {
                frame: root.screen-frame;
                frame-width: root.frame-width; frame-height: root.frame-height;
                finger(x, y) => { root.screen-touched(x, y); }
            }

            if !root.on-home && root.active-kind == 43 && root.active-app-name != "Wisp" : Rectangle {
                background: black;
                Image {
                    source: root.screen-frame;
                    image-fit: contain;
                    width: 100%; height: 100%;
                }
                // Clicks and touches, in the picture's own 640x360 pixels
                // (undoing the contain-fit); (-1, -1) when let go. The Grid
                // app presses keys with it; other full-screen apps ignore it.
                TouchArea {
                    property <float> sc: min(self.width / (root.frame-width * 1px), self.height / (root.frame-height * 1px));
                    property <float> fx: (self.mouse-x - (self.width - root.frame-width * 1px * sc) / 2) / 1px / sc;
                    property <float> fy: (self.mouse-y - (self.height - root.frame-height * 1px * sc) / 2) / 1px / sc;
                    pointer-event(e) => {
                        if e.kind == PointerEventKind.down {
                            root.screen-touched(fx, fy);
                        } else if e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel {
                            root.screen-touched(-1, -1);
                        }
                    }
                    moved => { if self.pressed { root.screen-touched(fx, fy); } }
                }
            }

            if !root.on-home && root.active-kind == 29 : BloomPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                play: root.pc-active;
                row-names: root.row-names;
                row-values: root.row-values;
                row-is-group: root.row-is-group;
                selected-row: root.selected-row;
                more-above: root.more-above;
                more-below: root.more-below;
                running: root.bloom-running;
                shape-index: root.bloom-shape-index;
                pattern-name: root.bloom-pattern-name;
                outer-x: root.bloom-outer-x;
                outer-y: root.bloom-outer-y;
                outer-active: root.bloom-outer-active;
                outer-lit: root.bloom-outer-lit;
                outer-flash-angle: root.bloom-outer-flash-angle;
                inner-x: root.bloom-inner-x;
                inner-y: root.bloom-inner-y;
                inner-lit: root.bloom-inner-lit;
                inner-frac: root.bloom-inner-frac;
                line-mid-x: root.bloom-line-mid-x;
                line-mid-y: root.bloom-line-mid-y;
                line-length: root.bloom-line-length;
                line-angle: root.bloom-line-angle;
                toggle-running => { root.f-clicked(2); }
            }
        }
        // Full-width panels (Anemone, Collection, Vector Filter, Forge) keep
        // their own layout; on the play view their list steps aside and the
        // shared play column sits in its place.
        if !root.on-home && root.pc-active && (root.active-kind == 29 || root.active-kind == 31 || root.active-kind == 33 || root.active-kind == 34) : PlayColumn {
            x: 18px; y: 4px;
            width: root.active-kind == 29 ? 244px : 300px;
            height: root.body-height - 8px;
            ink: root.live-ink; accent: root.accent; paper: root.live-bg;
            layer: root.pc-layer;
            dial-edited(i, delta) => { root.play-dial-edited(i, delta); }
                pad-pressed(i,down) => { root.pad-toggled(i,down); }
                layer-pressed => { root.f-clicked(1); }
                menu-pressed => { root.r1-presses += 1; }
                stick-moved(x,y) => { root.live-stick-x = x; root.live-stick-y = y; }
                hand-moved(i,value) => { if i == 0 {root.live-hand-l = value;} else {root.live-hand-r = value;} }
                dial-labels: root.pc-dial-labels; dial-values: root.pc-dial-values; dial-norms: root.pc-dial-norms; dial-knobs: root.pc-dial-knobs;
            knob2-extra: root.pc-knob2-extra;
            pad-labels: root.pc-pad-labels; pad-state: root.pc-pad-state;
            stick-x: root.pc-stick-x; stick-y: root.pc-stick-y; stick-label: root.pc-stick-label;
            hand-l: root.pc-hand-l; hand-r: root.pc-hand-r; hand-l-label: root.pc-hand-l-label; hand-r-label: root.pc-hand-r-label;
            line: root.pc-line; status: root.pc-status;
        }

        }

        if root.scale-visible && !root.on-home && !root.splash-active : ScalePanel {
            x: root.active-kind == 29 ? 278px : (root.active-kind == 31 || root.active-kind == 33 || root.active-kind == 34) ? 338px : max(278px, (root.display-width - 56px) * 0.48) + 38px; y: 4px;
            width: root.display-width - self.x - 18px; height: root.body-height - 8px;
            paper: root.live-bg; ink: root.live-ink; accent: root.accent;
            scale-name: root.scale-name; root-note: root.scale-root; notes: root.scale-notes; keys: root.scale-keys;
        }
        // The Deck over everything but the bars: tap a slot (or press its pad)
        // to jump; hold a slot in the top two rows to pin the current app there.
        if root.deck-open && !root.splash-active : Rectangle {
            width: root.display-width; height: root.display-height - 40px - 48px;
            background: root.screen-bg.with-alpha(0.96);
            Text { x: 18px; y: 10px; text: "DECK"; color: root.screen-ink; font-family: "JetBrains Mono"; font-size: 12px; font-weight: 700; letter-spacing: 3px; }
            Text { x: 70px; y: 10px; text: "PINNED  \u{B7}  RECENT        hold a slot to pin this app"; color: root.screen-ink.with-alpha(0.6); font-family: "JetBrains Mono"; font-size: 11px; letter-spacing: 1px; }
            for name[i] in root.deck-names : slot := Rectangle {
                property <bool> pinned: i < root.deck-pinned.length && root.deck-pinned[i];
                property <bool> here: i == root.deck-current;
                property <bool> empty: name == "";
                x: 18px + mod(i, 4) * 192px; y: 34px + floor(i / 4) * 82px; width: 184px; height: 74px; border-radius: 6px;
                background: i == root.deck-pressed ? root.accent : transparent;
                border-width: 1px; border-color: slot.here ? root.accent : slot.pinned ? root.screen-ink.with-alpha(0.7) : slot.empty ? root.screen-ink.with-alpha(0.12) : root.screen-ink.with-alpha(0.35);
                Text { x: 12px; y: 8px; text: i + 1; color: i == root.deck-pressed ? root.screen-bg : root.screen-ink.with-alpha(0.5); font-family: "JetBrains Mono"; font-size: 11px; }
                Text { x: 12px; y: 30px; width: parent.width - 24px; text: slot.empty ? "\u{2014}" : name; color: i == root.deck-pressed ? root.screen-bg : slot.here ? root.accent : slot.empty ? root.screen-ink.with-alpha(0.3) : root.screen-ink; font-family: "JetBrains Mono"; font-size: 17px; font-weight: slot.here || slot.pinned ? 700 : 500; overflow: elide; }
                Text { x: parent.width - self.width - 10px; y: 8px; text: slot.pinned ? "PIN" : (i < 8 ? "" : "RECENT"); color: root.screen-ink.with-alpha(0.45); font-family: "JetBrains Mono"; font-size: 9px; letter-spacing: 1px; }
                TouchArea {
                    property <bool> long: false;
                    pointer-event(e) => {
                        if e.kind == PointerEventKind.down { self.long = false; hold.running = true; }
                        else if e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel { hold.running = false; }
                    }
                    hold := Timer { interval: 650ms; running: false; triggered => { self.running = false; parent.long = true; root.deck-pin(i); } }
                    clicked => { if !self.long { root.deck-picked(i); } }
                }
            }
        }
        // Cover the complete display, including the title and footer. The
        // launcher is not instantiated during boot, so no rows can bleed out.
        if root.splash-active : Rectangle {
            y: root.hide-chrome ? 0px : -40px; width: root.display-width; height: root.display-height;
            background: root.screen-bg;
            if root.splash-is-szyk : Image {
                source: @image-url("../assets/svg_src/szyk_logo.svg");
                colorize: #ffffff;
                x: 24px; y: 20px; width: parent.width - 48px; height: parent.height - 40px;
                image-fit: contain;
            }
            if !root.splash-is-szyk : Image {
                source: @image-url("../assets/svg_src/rove_logo.svg");
                colorize: #ffffff;
                x: 24px; y: 20px; width: parent.width - 48px; height: parent.height - 40px;
                image-fit: contain;
            }
        }

        knob1-dragged(delta) => { root.knob1-delta += delta; }
        knob2-dragged(delta) => { root.knob2-delta += delta; }
    }
}

/// Which boot stage is currently showing -- see `startup_logo.rs`.
/// Own copy of `os.rs`'s `SplashStage` (that one's private to `Os`,
/// and this example doesn't otherwise depend on `os.rs` at all).
#[derive(Clone, Copy, PartialEq)]
enum SplashStage {
    Szyk,
    Rove,
}

/// Rasterizes a `startup_logo::Logo` (a pre-thresholded 1bpp bitmap,
/// drawn via `embedded_graphics` onto the same `FrameBuffer` the real
/// device's screen uses) into a `slint::Image` -- lets the boot
/// sequence reuse the exact same asset both binaries already share,
/// instead of needing a second, Slint-native copy of the logos.
/// Unlit pixels become fully transparent (not opaque black), so this
/// composites cleanly over whatever `screen-bg` is live at the time.
fn logo_to_slint_image(logo: &startup_logo::Logo) -> slint::Image {
    let mut fb = display::FrameBuffer::new();
    logo.draw_centered(&mut fb, embedded_graphics::pixelcolor::Rgb565::new(31, 63, 31));
    let mut pixel_buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(display::WIDTH as u32, display::HEIGHT as u32);
    let slice = pixel_buffer.make_mut_slice();
    for (dst, &packed) in slice.iter_mut().zip(fb.buffer().iter()) {
        let r = ((packed >> 16) & 0xFF) as u8;
        let g = ((packed >> 8) & 0xFF) as u8;
        let b = (packed & 0xFF) as u8;
        let a = if packed != 0 { 255 } else { 0 };
        *dst = slint::Rgba8Pixel { r, g, b, a };
    }
    slint::Image::from_rgba8(pixel_buffer)
}

/// Either console's rendered frame is already tightly-packed RGBA8 at
/// its own real `width x height` (see `RetroExtra::frame_w`/`frame_h`/
/// `frame_rgba` -- NES and SNES render at different resolutions, and
/// even games on the same console can differ), so this is a straight
/// byte copy into Slint's own pixel buffer type -- no format
/// conversion needed, unlike `logo_to_slint_image`'s packed-u32-
/// framebuffer source. Returns `None` for an empty/wrong-sized buffer
/// (no game loaded yet) rather than panicking on a slice-length
/// mismatch.
fn rgba_frame_to_slint_image(rgba: &[u8], width: u32, height: u32) -> Option<slint::Image> {
    if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
        return None;
    }
    let mut pixel_buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(width, height);
    let slice = pixel_buffer.make_mut_slice();
    for (dst, chunk) in slice.iter_mut().zip(rgba.chunks_exact(4)) {
        *dst = slint::Rgba8Pixel { r: chunk[0], g: chunk[1], b: chunk[2], a: 255 };
    }
    Some(slint::Image::from_rgba8(pixel_buffer))
}

/// One redesigned app's fixed (bg, ink/title, accent, dim) palette --
/// The four instrument redesigns have Slint-specific palettes; other
/// entries retain the values from `draw()` in `src/apps/
/// *.rs` (converted from its Rgb565 5/6/5 consts), so this Slint
/// dev-preview tool and the real device screen read as one design
/// per app, not two. Keyed by the app's manifest `name` (what
/// `apps_ref`'s own display name already is), not its id -- avoids
/// needing a second id lookup just for this.
///
/// Deliberately excludes Settings -- while inside Settings' own
/// screen, `live-accent`/`live-bg`/`live-ink` keep following the live
/// `ThemeColor` wheel it's editing (see the timer's own branch),
/// since overriding them with a fixed palette would defeat the whole
/// point of that screen. Every *other* app now has its own fixed
/// identity that the wheel no longer touches -- see this file's own
/// `live-accent`/`live-bg` doc comment for the "menu only" scoping
/// this enables.
#[allow(unreachable_code)]
fn app_palette(name: &str) -> Option<(slint::Color, slint::Color, slint::Color, slint::Color)> {
    fn c(hex: u32) -> slint::Color {
        slint::Color::from_rgb_u8(((hex >> 16) & 0xFF) as u8, ((hex >> 8) & 0xFF) as u8, (hex & 0xFF) as u8)
    }
    // Every app is black and white with the orange accent on what is selected:
    // no per-app palettes, they all follow the Settings colour wheel.
    return None;
    // (bg, ink/title, accent, dim)
    let (bg, ink, accent, dim): (u32, u32, u32, u32) = match name {
        "Analyzer" => (0x101b22, 0xe5eff3, 0x75dcd3, 0x81959e),
        "Synth" => (0x151c21, 0xe5eff3, 0x8adbc4, 0x81959e),
        "Forge" => (0x211b18, 0xeee5d9, 0xf0ac70, 0x967d6a),
        "Oracle" => (0x13122a, 0xece8fb, 0xe7c46e, 0x8a84ad),
        "Dexed" => (0x10211d, 0xe7f2e8, 0x8ed8b3, 0x8ba99b),
        "Vistas" => (0x171b2c, 0xf0eafa, 0xc5b1f4, 0xa198b8),
        "Chordsmith" => (0x181e2c, 0xf1ecdf, 0xf4c77d, 0xa5aec1),
        "Pulsar" => (0x1c1014, 0xf6e7ea, 0xff5d73, 0x9a6f78),
        "Tinkertone" => (0xece4d0, 0x2b2620, 0xd2532c, 0x8a7f6c),
        "Controller" => (0x0f1611, 0xdcefe0, 0x5fe07a, 0x6f8a74),
        "Vector Filter" => (0x101e25, 0xe4f0e8, 0x79e2cf, 0x729d9e),
        "Settings" => (0x14191f, 0xe7edf4, 0xa5bce9, 0x8994aa),
        "Anemone" => (0x0c1918, 0xe7edda, 0xd8f580, 0x203b33),
        "Visualizer" => (0x151b25, 0xebedf3, 0xf3b980, 0x8994aa),
        "Nebula" => (0x100821, 0xe6dbef, 0xa58af7, 0x8c75a5),
        "Umbra" => (0x0b1021, 0xe0e6ff, 0x9e93ff, 0x687399),
        "Magnito" => (0x211810, 0xfff3e6, 0xef9a71, 0xa48a77),
        "Rainmaker" => (0x101821, 0xd6e7ef, 0x73aac5, 0x52697b),
        "Tonestack" => (0xeee6d3, 0x3a2d21, 0x995020, 0x80715b),
        "Sample Drum" => (0x211c19, 0xefebe6, 0xff6919, 0x7b716b),
        "Starlab" | "StarLab" => (0x080c21, 0xd6e7ff, 0x8cbeff, 0x4a4d6b),
        "Beads" => (0x251d19, 0xf4e4cf, 0xeda76b, 0xa68c74),
        "MIDI Learn" => (0x191821, 0xeff3ef, 0xb5d2ff, 0x7b8e9c),
        "CV Out" => (0x191c21, 0xefefef, 0xffaa00, 0x6b7d84),
        "Natural Gate" => (0x191410, 0xefdbbd, 0xe4b569, 0xa68e6e),
        "Nautilus" => (0x001019, 0xdef7ef, 0x29dfc5, 0x3a696b),
        "Queen of Pentacles" => (0x081810, 0xe6ca7b, 0xd6ae3a, 0x4a6952),
        "Singularity" => (0x000400, 0xe6ffce, 0xbdff29, 0x5a793a),
        "Mixer" => (0x101820, 0xe2edf5, 0x76cddd, 0x81949f),
        "Cascade" => (0x081019, 0xe6f3ff, 0x7bdbff, 0x5a697b),
        "Orbit" => (0x15162b, 0xeeedfb, 0xbaa6ff, 0xf3c477),
        "Fracture" => (0x201525, 0xfff0ed, 0xfb87b1, 0xa5e8ed),
        "Ghosts" => (0x122024, 0xe6efee, 0x9ccecb, 0xc8b9e8),
        "Swarm" => (0x172019, 0xedf2d9, 0xd2eb8b, 0xeea777),
        "Mutant" => (0x221827, 0xf2eafa, 0xc8a4f7, 0xeea6b2),
        "Constellation" => (0x111d2b, 0xe9f0f7, 0x91c8f1, 0xf1c69e),
        "Tape Machine" => (0xe9e1cc, 0x302f28, 0x98602f, 0x437a71),
        "Dream" => (0x171a2a, 0xeeeafa, 0xc0b0ef, 0xf2b89c),
        "Portal" => (0x111f24, 0xe4eff1, 0x80d9cc, 0xa9b7ef),
        "Reference" => (0xeae4d5, 0x283434, 0x347c76, 0xb96547),
        "Field" => (0x14211e, 0xe8efe1, 0xbfe091, 0xf2b37f),
        "Sample Hunter" => (0x242018, 0xf5ecdc, 0xf0bc70, 0x99c5a4),
        "Studio" => (0x16202a, 0xe7eef6, 0x9ebee5, 0xe4ad8e),
        "Scope" => (0x101f22, 0xe3f0e9, 0x78d6c4, 0xeec77f),
        "Vinyl" => (0x241c22, 0xf3e8de, 0xdca5b5, 0xd6c083),
        "Practice" => (0xe6e8de, 0x273734, 0x387d6c, 0xac684a),
        "Radio" => (0x161d2b, 0xecedf6, 0x94b1ed, 0xdf9fbd),
        "Master" => (0x1d1c27, 0xecebf5, 0xb9b1e6, 0xe4c287),
        "Memories" => (0xe8e0cf, 0x3d3932, 0x8a6347, 0x5d8276),
        "Morph" => (0x101e24, 0xeaf3ec, 0x9fe7c3, 0xf8b489),
        "Madness" => (0x080408, 0xffe3f7, 0xff2d94, 0x7b4963),
        "Pam's Workout" => (0x151715, 0xf2e9ce, 0xf6bd46, 0x8e805e),
        "Prism" => (0x080410, 0xefe3ff, 0xb565ff, 0x6b597b),
        "Sequencer" => (0x080408, 0xffe3de, 0xff393a, 0x7b5152),
        "Turing Machine" => (0xebe8de, 0x232e3a, 0x286c9c, 0x657887),
        "Voltage" => (0x101819, 0xdef3ef, 0x4acea5, 0x4a6963),
        "Tape" => (0x201b19, 0xf5e6d6, 0xfa986d, 0xa18b7e),
        _ => return None,
    };
    Some((c(bg), c(ink), c(accent), c(dim)))
}

#[path = "slint_common/launcher.rs"]
mod launcher;

fn apply_scale_visual(ui: &LiveHomeScreen, info: Option<app::music_scales::ScaleInfo>) {
    ui.set_scale_visible(info.is_some());
    if let Some(info)=info {
        ui.set_scale_name(info.name.into()); ui.set_scale_root(info.root.into());ui.set_scale_notes(info.notes.into());
        ui.set_scale_keys(Rc::new(slint::VecModel::from(info.keys)).into());
    }
}

/// The shared play column (play_kit.rs) when the app is on its play
/// view; otherwise the parameter list shows.
fn model_matches<T: Clone + PartialEq + 'static>(model: &slint::ModelRc<T>, values: &[T]) -> bool {
    use slint::Model;
    model.row_count() == values.len() && values.iter().enumerate().all(|(i,value)| model.row_data(i).as_ref() == Some(value))
}

// Shared play dials expose the same labels/order as instrument settings.
// Use the app's existing edit API, preserving ranges, quantization and side effects.
/// The Deck's state: what is pinned, and the hold in progress.
struct Deck {
    pinned: Vec<Option<String>>,
    open: bool,
    close: bool,
    down_at: Option<std::time::Instant>,
    opened_this_hold: bool,
    prev_grid: [bool; 16],
    pad_down: [Option<std::time::Instant>; 16],
    pick: Option<usize>,
    pin: Option<usize>,
    /// The slots as last shown, for the pad lights.
    shown: Vec<Option<String>>,
    current_slot: Option<usize>,
}

impl Deck {
    /// Pad lights while the Deck is open: yellow pinned, green recent, blue
    /// the app you are in, off for an empty slot.
    fn pad_lights(&self) -> Option<[led_output::PadColor; 16]> {
        if !self.open { return None; }
        let mut out = [led_output::PadColor::Off; 16];
        for (i, slot) in self.shown.iter().enumerate().take(16) {
            out[i] = if self.current_slot == Some(i) { led_output::PadColor::Blue }
                else if slot.is_none() { led_output::PadColor::Off }
                else if i < 8 { led_output::PadColor::Yellow }
                else { led_output::PadColor::Green };
        }
        Some(out)
    }
    fn path() -> std::path::PathBuf {
        std::env::var_os("PORTAMAX_SAVES_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves"))).join("deck.json")
    }
    fn load() -> Deck {
        let mut pinned: Vec<Option<String>> = vec![None; 8];
        if let Ok(text) = std::fs::read_to_string(Self::path()) {
            if let Ok(v) = serde_json::from_str::<Vec<Option<String>>>(&text) {
                for (i, p) in v.into_iter().take(8).enumerate() { pinned[i] = p; }
            }
        }
        Deck { pinned, open: false, close: false, down_at: None, opened_this_hold: false, prev_grid: [false; 16], pad_down: [None; 16], pick: None, pin: None, shown: Vec::new(), current_slot: None }
    }
    fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        if let Ok(text) = serde_json::to_string(&self.pinned) { let _ = std::fs::write(path, text); }
    }
    /// The 16 slots: the pinned eight, then the most recent eight not pinned
    /// (the current app first among them).
    fn slots(&self, recent: &[String], current: Option<&str>) -> Vec<Option<String>> {
        let mut out: Vec<Option<String>> = self.pinned.clone();
        let mut rest: Vec<String> = Vec::new();
        if let Some(c) = current { rest.push(c.to_string()); }
        for r in recent {
            if !rest.contains(r) { rest.push(r.clone()); }
        }
        rest.retain(|r| !self.pinned.iter().any(|p| p.as_deref() == Some(r.as_str())));
        for i in 0..8 { out.push(rest.get(i).cloned()); }
        out
    }
}

/// The menu's window: the full-screen menu is paged (a page of `visible`
/// rows, the one the selection is on), an instrument's side list scrolls as
/// the app windows it. Returns (rows, selected in window, more above, more
/// below, first row shown, rows in all).
fn menu_window(app: &mut dyn app::App, wide: bool, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool, usize, usize) {
    if wide {
        let rows = app.slint_rows();
        let total = rows.len();
        let visible = visible.max(1);
        let selected = app.slint_selected().min(total.saturating_sub(1));
        let top = selected / visible * visible;
        let end = (top + visible).min(total);
        return (rows[top.min(total)..end].to_vec(), selected - top, top > 0, end < total, top, total);
    }
    let (rows, sel, above, below) = app.slint_windowed_rows(visible);
    let (top, total, _) = app::menu_scroll();
    (rows, sel, above, below, top, total)
}

/// Where a value sits on its own scale, when the value says so: "0.62" on
/// 0..1, "50%" or "+4%" on its percent, "on"/"off". Anything else: None.
fn value_norm(v: &str) -> Option<f32> {
    let t = v.trim();
    match t.to_ascii_lowercase().as_str() {
        "on" | "yes" | "true" => return Some(1.0),
        "off" | "no" | "false" => return Some(0.0),
        _ => {}
    }
    if let Some(p) = t.strip_suffix('%') {
        let n: f32 = p.trim().parse().ok()?;
        return Some(if p.trim().starts_with('+') || p.trim().starts_with('-') { (n + 100.0) / 200.0 } else { n / 100.0 }.clamp(0.0, 1.0));
    }
    let n: f32 = t.parse().ok()?;
    if t.contains('.') && (-1.0..=1.0).contains(&n) {
        return Some(if t.starts_with('+') || t.starts_with('-') { (n + 1.0) / 2.0 } else { n });
    }
    None
}

/// A slider row following the finger: each tick nudges the app's own knob by the number of steps the last nudge taught us are worth one unit of the value, until the value reads where the finger is.
struct Slide { idx: usize, row: i32, target: f32, gain: f32, last: Option<(f32, i32)>, stall: u32 }

/// Models are replaced only when their content changed: rebuilding a list every tick destroys the tile under the finger between press and release, so a tap never lands.
fn changed(key: &'static str, v: &Vec<String>) -> bool {
    thread_local!{ static SEEN: std::cell::RefCell<std::collections::HashMap<&'static str, Vec<String>>> = Default::default(); }
    SEEN.with(|m| { let mut m = m.borrow_mut(); if m.get(key) == Some(v) { false } else { m.insert(key, v.clone()); true } })
}

/// Where Play is: Home's PLAY tile opens the hub; from there the rigs or
/// the apps. A Rig is shown as boxes (`rig::Rig` + `rig_boxes`), the picker
/// fills one box.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlayView { Off, Hub, Rigs, Rig, Picker, Map }

/// Which box of the rig the picker is filling.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Slot { Voice, Effect(usize), NewEffect, Mover(usize), NewMover }

/// One box on the Rig screen: kind (0 voice, 1 effect, 2 add-effect, 3 out,
/// 4 mover, 5 add-mover), what it holds.
#[derive(Clone, Debug)]
struct Box_ { kind: i32, label: String, title: String, sub: String, slot: Slot }

struct Play {
    view: PlayView,
    hub_sel: usize,
    book: rig::RigBook,
    roles: rig::Roles,
    rig_sel: usize,
    /// The rig on screen (a copy of the book's; Save writes it back).
    draft: Option<rig::Rig>,
    draft_index: Option<usize>,
    box_sel: usize,
    /// What the last apply could not do.
    status: String,
    /// The app was opened from the rig: F1 goes back to it.
    in_rig: bool,
    /// The rig wired on the device right now (released when another is opened or F3 stops it).
    applied: Option<rig::Rig>,
    // The picker.
    slot: Slot,
    kind_sel: usize,
    item_sel: usize,
    // Touch events, taken by the timer.
    pending: Vec<PlayEvent>,
    recent: String,
}

#[derive(Clone, Debug)]
enum PlayEvent { Hub(usize), Rig(usize), Box(usize), Hold(usize), Save(bool), Kind(usize), Item(usize) }

#[derive(Clone, Debug)]
enum MapEvent { Tab(usize), NewPatch, AddApp, Drag(usize, f32, f32), Tap(usize), Hold(usize), Back, Row(usize), RowHold(usize), Choice(usize), Cancel }

enum MapPick { Link(patch::Link), Unplug(Vec<usize>), Depth(usize, f32), Add(String) }

const PATCH_NAMES: [&str; 8] = ["Drift", "Pulse", "Bloom", "Tide", "Ember", "Haze", "Echo", "Moss"];

/// The Patch map's state: every saved patch is a tab; links are made real on
/// the buses the first time the map opens.
struct MapUi {
    book: patch::PatchBook,
    tab: usize,
    ports: std::collections::HashMap<String, patch_map::Ports>,
    cats: std::collections::HashMap<String, String>,
    zoom: Option<String>,
    choices: Vec<(String, MapPick)>,
    choices_title: String,
    pending: Vec<MapEvent>,
    status: String,
    ready: bool,
    dirty: Option<std::time::Instant>,
    boxes: Rc<slint::VecModel<MapBox>>,
    cables_key: String,
    rows_key: String,
}

impl MapUi {
    fn new() -> Self {
        Self {
            book: patch::PatchBook { patches: Vec::new() }, tab: 0, ports: Default::default(), cats: Default::default(), zoom: None, choices: Vec::new(),
            choices_title: String::new(), pending: Vec::new(), status: String::new(), ready: false, dirty: None,
            boxes: Rc::new(slint::VecModel::default()), cables_key: String::new(), rows_key: String::new(),
        }
    }
}

/// One frame of the map: take the touches, change the patch, make it true on
/// the device, hand the screen what to draw.
fn map_frame(ui: &LiveHomeScreen, m: &mut MapUi, roles: &rig::Roles, apps: &mut [(String, Box<dyn app::App>)], w: &rig::Wiring, open_app: &mut Option<String>, leave: &mut bool) {
    use slint::Model;
    if !m.ready {
        m.ports = patch_map::port_book(&roles.manifests);
        m.cats = roles.manifests.iter().map(|x| (x.name.clone(), x.category.to_uppercase())).collect();
        m.book = patch::PatchBook::load();
        if m.book.patches.is_empty() {
            m.book.patches.push(patch::Patch::new(PATCH_NAMES[0]));
            let _ = m.book.save(0);
        }
        let mut problems = Vec::new();
        for p in m.book.patches.iter_mut() { problems.extend(p.apply(apps, roles, w)); }
        if !problems.is_empty() { m.status = problems.join(" \u{B7} "); }
        ui.set_map_boxes(m.boxes.clone().into());
        m.ready = true;
    }
    let n = m.book.patches.len();
    m.tab = m.tab.min(n - 1);
    let hide: Vec<String> = roles.manifests.iter().filter(|x| x.category == "system").map(|x| x.name.clone()).collect();
    let events = std::mem::take(&mut m.pending);
    for e in events {
        let tab = m.tab;
        match e {
            MapEvent::Tab(i) => { if i < n { m.tab = i; m.zoom = None; m.choices.clear(); m.choices_title.clear(); m.status.clear(); } }
            MapEvent::NewPatch => {
                let name = PATCH_NAMES.iter().find(|x| !m.book.patches.iter().any(|p| p.name == **x)).map(|x| x.to_string()).unwrap_or_else(|| format!("Patch {}", n + 1));
                m.book.patches.push(patch::Patch::new(&name));
                m.tab = m.book.patches.len() - 1;
                let _ = m.book.save(m.tab);
                m.zoom = None;
            }
            MapEvent::AddApp => {
                let hide_refs: Vec<&str> = hide.iter().map(|x| x.as_str()).collect();
                let names = patch_map::addable(&m.ports, &m.book.patches[tab], &hide_refs);
                m.choices_title = format!("ADD AN APP TO {}", m.book.patches[tab].name.to_uppercase());
                m.choices = names.into_iter().map(|x| (x.clone(), MapPick::Add(x))).collect();
            }
            MapEvent::Drag(i, dx, dy) => {
                let p = &mut m.book.patches[tab];
                if let Some(b) = p.boxes.get(i).cloned() {
                    p.move_box(&b.app, (b.x + dx).clamp(0.0, patch_map::CANVAS_W - patch_map::BOX_W), (b.y + dy).clamp(0.0, patch_map::CANVAS_H - patch_map::BOX_H));
                    m.dirty = Some(std::time::Instant::now());
                }
            }
            MapEvent::Tap(i) => { if let Some(b) = m.book.patches[tab].boxes.get(i) { *open_app = Some(b.app.clone()); } }
            MapEvent::Hold(i) => { if let Some(b) = m.book.patches[tab].boxes.get(i) { m.zoom = Some(b.app.clone()); m.status.clear(); } }
            MapEvent::Back => {
                if !m.choices.is_empty() || !m.choices_title.is_empty() { m.choices.clear(); m.choices_title.clear(); }
                else if m.zoom.is_some() { m.zoom = None; m.status.clear(); }
                else { *leave = true; }
            }
            MapEvent::Cancel => { m.choices.clear(); m.choices_title.clear(); }
            MapEvent::Row(i) => {
                let Some(app) = m.zoom.clone() else { continue };
                let Some(ports) = m.ports.get(&app).cloned() else { continue };
                let rows = patch_map::zoom_rows(&app, &ports, &m.book.patches[tab]);
                if i == rows.len() {
                    // Take the app off this map; its cables go with it.
                    let gone = m.book.patches[tab].remove(&app);
                    for l in &gone { patch::release_link(l, &m.book.patches[tab].links, apps, w); }
                    m.zoom = None;
                    let _ = m.book.save(tab);
                    continue;
                }
                let Some(row) = rows.get(i) else { continue };
                m.choices.clear();
                if row.linked { m.choices.push(("UNPLUG".into(), MapPick::Unplug(row.links.clone()))); }
                if row.input {
                    if row.linked && row.kind == patch_map::Kind::Mod {
                        for d in [0.25f32, 0.5, 1.0] { m.choices.push((format!("DEPTH {:.0}%", d * 100.0), MapPick::Depth(row.links[0], d))); }
                    }
                    for (label, link) in patch_map::candidates(&app, row, &m.book.patches[tab], &m.ports) { m.choices.push((label, MapPick::Link(link))); }
                    m.choices_title = format!("{} \u{B7} {}", app.to_uppercase(), row.label.to_uppercase());
                } else if row.linked {
                    m.choices_title = format!("{} \u{B7} {}", app.to_uppercase(), row.label.to_uppercase());
                } else {
                    m.choices.clear();
                    m.status = "Outputs are plugged from the input side: open the app you want to feed.".into();
                }
            }
            MapEvent::RowHold(i) => {
                let Some(app) = m.zoom.clone() else { continue };
                let Some(ports) = m.ports.get(&app).cloned() else { continue };
                let rows = patch_map::zoom_rows(&app, &ports, &m.book.patches[tab]);
                if let Some(row) = rows.get(i) {
                    let mut ix = row.links.clone();
                    ix.sort_unstable_by(|a, b| b.cmp(a));
                    for l in ix { m.book.patches[tab].unlink(l, apps, w); }
                    let _ = m.book.save(tab);
                }
            }
            MapEvent::Choice(c) => {
                if c >= m.choices.len() { continue; }
                let (_, pick) = m.choices.remove(c);
                m.choices.clear();
                m.choices_title.clear();
                m.status.clear();
                match pick {
                    MapPick::Add(name) => { m.book.patches[tab].add(&name); }
                    MapPick::Unplug(mut ix) => {
                        ix.sort_unstable_by(|a, b| b.cmp(a));
                        for l in ix { m.book.patches[tab].unlink(l, apps, w); }
                    }
                    MapPick::Depth(li, d) => {
                        let p = &mut m.book.patches[tab];
                        if let Some(patch::Link::Mod { source, target, .. }) = p.links.get(li).cloned() {
                            p.unlink(li, apps, w);
                            if let Err(e) = p.link(patch::Link::Mod { source, target, depth: d, lane: 0 }, apps, roles, w) { m.status = e; }
                        }
                    }
                    MapPick::Link(link) => {
                        let p = &mut m.book.patches[tab];
                        // Notes and audio have one feeder: a new one replaces the old.
                        if !matches!(link, patch::Link::Mod { .. }) {
                            let old: Vec<usize> = p.links.iter().enumerate().filter(|(_, l)| l.kind_name() == link.kind_name() && l.to_app() == link.to_app()).map(|(i, _)| i).collect();
                            for i in old.into_iter().rev() { p.unlink(i, apps, w); }
                        }
                        if let Err(e) = p.link(link, apps, roles, w) { m.status = e; }
                    }
                }
                let _ = m.book.save(tab);
            }
        }
    }
    if m.dirty.is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(600)) {
        let _ = m.book.save(m.tab);
        m.dirty = None;
    }

    // The screen.
    let tab = m.tab;
    let patch = &m.book.patches[tab];
    let tabs: Vec<slint::SharedString> = m.book.patches.iter().map(|p| p.name.as_str().into()).collect();
    ui.set_map_tabs(Rc::new(slint::VecModel::from(tabs)).into());
    ui.set_map_tab_sel(tab as i32);
    ui.set_rig_name(patch.name.as_str().into());
    let want: Vec<MapBox> = patch.boxes.iter().map(|b| {
        let (i, o) = m.ports.get(&b.app).map(patch_map::chips).unwrap_or(([false; 3], [false; 3]));
        let mask = |v: [bool; 3]| (v[0] as i32) | ((v[1] as i32) << 1) | ((v[2] as i32) << 2);
        MapBox { name: b.app.as_str().into(), x: b.x, y: b.y, sel: m.zoom.as_deref() == Some(b.app.as_str()), ins: mask(i), outs: mask(o), sub: m.cats.get(&b.app).cloned().unwrap_or_default().into() }
    }).collect();
    if m.boxes.row_count() != want.len() {
        m.boxes.set_vec(want);
    } else {
        for (i, v) in want.into_iter().enumerate() {
            if m.boxes.row_data(i).as_ref() != Some(&v) { m.boxes.set_row_data(i, v); }
        }
    }
    let cables = patch_map::cables(patch);
    let key = format!("{:?}", cables.iter().map(|c| (&c.path, c.kind, &c.label)).collect::<Vec<_>>());
    if key != m.cables_key {
        let v: Vec<MapCable> = cables.iter().map(|c| MapCable { path: c.path.as_str().into(), kind: c.kind, label: c.label.as_str().into(), mx: c.mid.0, my: c.mid.1 }).collect();
        ui.set_map_cables(Rc::new(slint::VecModel::from(v)).into());
        m.cables_key = key;
    }
    match &m.zoom {
        Some(app) => {
            ui.set_map_zoom_title(app.to_uppercase().into());
            let rows = m.ports.get(app).map(|p| patch_map::zoom_rows(app, p, patch)).unwrap_or_default();
            let key = format!("{:?}", rows.iter().map(|r| (&r.label, &r.value, r.linked, r.input)).collect::<Vec<_>>());
            if key != m.rows_key {
                let mut v: Vec<MapRow> = rows.iter().map(|r| MapRow { kind: r.kind as i32, input: r.input, label: r.label.as_str().into(), value: r.value.as_str().into(), linked: r.linked }).collect();
                v.push(MapRow { kind: 2, input: false, label: "REMOVE FROM THIS PATCH".into(), value: "tap".into(), linked: false });
                ui.set_map_zoom_rows(Rc::new(slint::VecModel::from(v)).into());
                m.rows_key = key;
            }
        }
        None => { ui.set_map_zoom_title("".into()); m.rows_key.clear(); }
    }
    ui.set_map_choices_title(m.choices_title.as_str().into());
    let labels: Vec<slint::SharedString> = m.choices.iter().map(|(l, _)| l.as_str().into()).collect();
    ui.set_map_choices(Rc::new(slint::VecModel::from(labels)).into());
    ui.set_map_status(m.status.as_str().into());
    ui.set_hint_text("BACK GOES UP ONE LEVEL \u{B7} MIXER OPENS THE MIXER".into());
}

const MOVER_KINDS: [&str; 3] = ["Play notes", "Move a dial", "Follow the audio"];

impl Play {
    fn new(manifests: Vec<manifest::AppManifest>) -> Self {
        Self {
            view: PlayView::Off, hub_sel: 0, book: rig::RigBook::load(), roles: rig::Roles::new(manifests), rig_sel: 0,
            draft: None, draft_index: None, box_sel: 0, status: String::new(), in_rig: false, applied: None,
            slot: Slot::Voice, kind_sel: 0, item_sel: 0, pending: Vec::new(), recent: String::new(),
        }
    }

    /// The boxes of the rig on screen, voice first, then the movers.
    fn boxes(&self, mixer: &mixer_bus::MixerBus) -> Vec<Box_> {
        let Some(r) = &self.draft else { return Vec::new() };
        let mut out = Vec::new();
        out.push(match &r.voice {
            Some(v) => Box_ { kind: 0, label: "VOICE".into(), title: v.clone(), sub: self.roles.description(v), slot: Slot::Voice },
            None => Box_ { kind: 0, label: "VOICE".into(), title: "pick one".into(), sub: "every rig starts with a voice".into(), slot: Slot::Voice },
        });
        for (i, e) in r.effects.iter().enumerate() {
            out.push(Box_ { kind: 1, label: format!("EFFECT {}", i + 1), title: e.clone(), sub: self.roles.description(e), slot: Slot::Effect(i) });
        }
        if r.effects.len() < 3 {
            out.push(Box_ { kind: 2, label: "".into(), title: "+ effect".into(), sub: "".into(), slot: Slot::NewEffect });
        }
        let last = r.effects.last().cloned().or_else(|| r.voice.clone()).unwrap_or_default();
        let names = mixer.names();
        let strip = names.iter().position(|n| *n == last);
        let level = strip.and_then(|i| mixer.level(i)).map(|l| l.get()).unwrap_or(1.0);
        let db = if level > 0.0001 { format!("{:+.1} dB", 20.0 * level.log10()) } else { "muted".into() };
        out.push(Box_ { kind: 3, label: "OUT".into(), title: strip.map(|i| format!("Mixer {}", i + 1)).unwrap_or_else(|| "Mixer".into()), sub: db, slot: Slot::Voice });
        for (i, m) in r.movers.iter().enumerate() {
            out.push(Box_ { kind: 4, label: m.kind_name().into(), title: m.app().into(), sub: m.summary(), slot: Slot::Mover(i) });
        }
        if r.movers.len() < 3 {
            out.push(Box_ { kind: 5, label: "".into(), title: "+ add a mover".into(), sub: "".into(), slot: Slot::NewMover });
        }
        out
    }

    /// Opens the picker for `slot`.
    fn pick(&mut self, slot: Slot) {
        self.slot = slot;
        self.kind_sel = 0;
        self.item_sel = 0;
        self.view = PlayView::Picker;
    }

    fn picker_kinds(&self) -> Vec<String> {
        match self.slot {
            Slot::Voice => vec!["The voice".into()],
            Slot::Effect(_) | Slot::NewEffect => vec!["An effect".into()],
            Slot::Mover(_) | Slot::NewMover => MOVER_KINDS.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// The items the picker offers for the chosen kind, with a line each.
    fn picker_items(&self) -> Vec<(String, String)> {
        let voice = self.draft.as_ref().and_then(|r| r.voice.clone());
        let dials = |p: &Play| -> Vec<(String, String)> {
            let mut apps: Vec<String> = voice.iter().cloned().collect();
            if let Some(r) = &p.draft { apps.extend(r.effects.iter().cloned()); }
            apps.iter().flat_map(|a| p.roles.mod_inputs(a).into_iter().filter(|m| !m.starts_with("Mixer:")).map(move |m| (m.clone(), format!("a dial of {a}")))).collect()
        };
        match self.slot {
            Slot::Voice => self.roles.voices().into_iter().map(|v| (v.clone(), self.roles.description(&v))).collect(),
            Slot::Effect(_) | Slot::NewEffect => self.roles.effects().into_iter().map(|v| (v.clone(), self.roles.description(&v))).collect(),
            Slot::Mover(_) | Slot::NewMover => match self.kind_sel {
                0 => self.roles.note_sources().into_iter().map(|v| (v.clone(), self.roles.description(&v))).collect(),
                _ => dials(self),
            },
        }
    }

    /// Fills the slot with item `i` of the picker and goes back to the rig.
    fn choose(&mut self, i: usize) {
        let items = self.picker_items();
        let Some((name, _)) = items.get(i).cloned() else { return };
        let lane = self.draft.as_ref().map(|r| r.free_lane()).unwrap_or(0);
        let Some(r) = self.draft.as_mut() else { return };
        match self.slot {
            Slot::Voice => r.voice = Some(name),
            Slot::Effect(k) => { if k < r.effects.len() { r.effects[k] = name; } }
            Slot::NewEffect => r.effects.push(name),
            Slot::Mover(_) | Slot::NewMover => {
                let mover = match self.kind_sel {
                    0 => rig::Mover::Notes { app: name },
                    1 => rig::Mover::Dial { lane, shape: "Sine".into(), clock: "x1".into(), target: name, depth: 0.3 },
                    _ => rig::Mover::Audio { lane, target: name, depth: 0.5 },
                };
                if let Slot::Mover(k) = self.slot { if k < r.movers.len() { r.movers[k] = mover; } } else { r.movers.push(mover); }
            }
        }
        self.view = PlayView::Rig;
    }

    /// Removes what the slot holds (a held empty box, or OK on it twice).
    fn clear(&mut self, slot: Slot) {
        let Some(r) = self.draft.as_mut() else { return };
        match slot {
            Slot::Effect(k) => { if k < r.effects.len() { r.effects.remove(k); } }
            Slot::Mover(k) => { if k < r.movers.len() { r.movers.remove(k); } }
            _ => {}
        }
    }

    fn open_rig(&mut self, i: usize) {
        let n = self.book.rigs.len();
        if i >= n {
            // The last tile: a new rig, starting with its voice.
            let name = format!("Rig {}", n + 1);
            self.draft = Some(rig::Rig::new(&name));
            self.draft_index = None;
            self.box_sel = 0;
            self.status.clear();
            self.view = PlayView::Rig;
            self.pick(Slot::Voice);
            return;
        }
        self.draft = Some(self.book.rigs[i].clone());
        self.draft_index = Some(i);
        self.rig_sel = i;
        self.box_sel = 0;
        self.status.clear();
        self.view = PlayView::Rig;
    }

    fn save(&mut self, copy: bool) {
        let Some(mut r) = self.draft.clone() else { return };
        if copy || r.preset {
            r.name = format!("{} {}", r.name.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' '), self.book.rigs.len() + 1);
            r.path = None;
        }
        match self.book.save(r) {
            Ok(i) => { self.draft = Some(self.book.rigs[i].clone()); self.draft_index = Some(i); self.rig_sel = i; self.status = "saved".into(); }
            Err(e) => self.status = format!("could not save: {e}"),
        }
    }
}

/// Hold a Rove dial: the sheet that says what moves it. The mover is a CV
/// Tools lane aimed at the dial's ModBus input ("App: Param"), made or
/// found when the sheet opens; every edit here is the lane's own setting.
struct ModSheet {
    open: bool,
    app: usize,
    app_name: String,
    dial: usize,
    label: String,
    target: Option<usize>,
    lane: Option<usize>,
    spec: app::CvLaneSpec,
    sel: usize,
    pending: Vec<ModEvent>,
}

#[derive(Clone, Copy, Debug)]
enum ModEvent { Held(usize), Row(usize), Edit(usize, i32), Remove, Close }

/// A dial whose app has no mod-bus input of its own, moved from outside: the shell turns the app's own dial, at control rate, so that it reads its resting value plus what the lane puts on the bus. Only for values that state their own scale (a percent, 0..1, on/off).
struct GenMod { app: usize, label: String, target: usize, base: f32, prev_v: f32, gain: f32, last: Option<(f32, i32)>, primed: bool }

fn run_generic_mods(gens: &mut Vec<GenMod>, apps: &mut [(String, Box<dyn app::App>)], modbus: &modbus::ModBus) {
    for g in gens.iter_mut() {
        let settings = apps[g.app].1.instrument_settings();
        let Some(idx) = settings.iter().position(|s| s.label == g.label) else { continue };
        let Some(cur) = value_norm(&settings[idx].value) else { continue };
        let v = modbus.peek(g.target).unwrap_or(0.0);
        if !g.primed { g.base = cur; g.primed = true; }
        // Learn what one step is worth from the last nudge.
        if let Some((before, steps)) = g.last.take() {
            let moved = cur - before;
            if steps != 0 && moved.abs() > 1e-4 { g.gain = (moved / steps as f32).abs().clamp(1e-3, 0.5); }
        }
        // Somebody turned the dial themselves: that is the new resting value.
        let expected = (g.base + g.prev_v).clamp(0.0, 1.0);
        if (cur - expected).abs() > 0.03 { g.base = (cur - g.prev_v).clamp(0.0, 1.0); }
        g.prev_v = v;
        let desired = (g.base + v).clamp(0.0, 1.0);
        let diff = desired - cur;
        if diff.abs() < 0.012 { continue; }
        let steps = ((diff / g.gain).round() as i32).clamp(-8, 8);
        let steps = if steps == 0 { if diff > 0.0 { 1 } else { -1 } } else { steps };
        apps[g.app].1.adjust_setting(idx, steps);
        g.last = Some((cur, steps));
    }
}

const MOD_SHAPES: [&str; 13] = ["Ramp Up", "Ramp Down", "Hump", "Square", "Triangle", "Sine", "Euclid", "S&H", "Smooth Random", "Curve", "Envelope", "Follower", "Manual"];
const MOD_CLOCKS: [&str; 9] = ["/8", "/4", "/2", "x1", "x2", "x3", "x4", "x8", "x16"];

impl ModSheet {
    fn new() -> Self {
        Self { open: false, app: 0, app_name: String::new(), dial: 0, label: String::new(), target: None, lane: None, spec: app::CvLaneSpec { shape: "Sine".into(), clock: "x1".into(), target: 0, level: 0.3, follow: None, from: None, invert: false }, sel: 0, pending: Vec::new() }
    }

    /// The ModBus input a dial of `app` is, by its label ("Rings: Position").
    fn target_of(modbus: &modbus::ModBus, app: &str, label: &str) -> Option<usize> {
        let want = format!("{app}: {label}").to_lowercase();
        modbus.names().iter().position(|n| n.to_lowercase() == want)
    }

    fn rows(&self, modbus: &modbus::ModBus) -> (Vec<String>, Vec<String>) {
        let (from, out_label, out) = match self.spec.from {
            Some(src) => {
                let full = modbus.source_label(src);
                let (app, name) = modbus::split_name(&full);
                (app.to_string(), "Output".to_string(), name.to_string())
            }
            None => ("Own shape".to_string(), "Shape".to_string(), self.spec.shape.clone()),
        };
        (
            vec!["From".into(), out_label, "Depth".into(), "Direction".into()],
            vec![from, out, format!("{:.0}%", self.spec.level * 100.0), if self.spec.invert { "inverted".into() } else { "as drawn".into() }],
        )
    }

    /// Steps row `row` by `delta`.
    fn edit(&mut self, row: usize, delta: i32, modbus: &modbus::ModBus) {
        match row {
            0 => {
                // Own shape, then every app that publishes modulation outputs.
                let apps = modbus.source_apps();
                let cur = self.spec.from.and_then(|s| apps.iter().position(|(_, v)| v.contains(&s))).map_or(0, |i| i + 1) as i32;
                let next = (cur + delta.signum()).rem_euclid(apps.len() as i32 + 1) as usize;
                if next == 0 {
                    self.spec.from = None;
                    self.spec.shape = "Sine".into();
                } else {
                    self.spec.from = apps[next - 1].1.first().copied();
                    self.spec.shape = "From app".into();
                }
            }
            1 => {
                if let Some(src) = self.spec.from {
                    // The next output of the same app.
                    let apps = modbus.source_apps();
                    if let Some((_, outs)) = apps.iter().find(|(_, v)| v.contains(&src)) {
                        let i = outs.iter().position(|o| *o == src).unwrap_or(0) as i32;
                        self.spec.from = Some(outs[(i + delta.signum()).rem_euclid(outs.len() as i32) as usize]);
                    }
                } else {
                    let i = MOD_SHAPES.iter().position(|s| *s == self.spec.shape).unwrap_or(0) as i32;
                    self.spec.shape = MOD_SHAPES[(i + delta.signum()).rem_euclid(MOD_SHAPES.len() as i32) as usize].into();
                }
            }
            2 => self.spec.level = (self.spec.level + delta as f32 * 0.05).clamp(0.0, 1.0),
            _ => self.spec.invert = delta > 0,
        }
    }
}

/// Once a frame for the Rove app on screen: the sheet's events, and the
/// dials' modulation rings from the lanes aimed at them.
fn mod_sheet_frame(ui: &LiveHomeScreen, m: &mut ModSheet, app_name: &str, app_idx: usize, dials: &[(String, f32)], apps: &mut [(String, Box<dyn app::App>)], modbus: &modbus::ModBus, gens: &mut Vec<GenMod>) {
    let cv = apps.iter().position(|(n, _)| n == rig::CV_TOOLS);
    let events = std::mem::take(&mut m.pending);
    for e in events {
        match e {
            ModEvent::Held(i) => {
                let Some((label, _)) = dials.get(i) else { continue };
                m.open = true; m.app = app_idx; m.app_name = app_name.into(); m.dial = i; m.label = label.clone(); m.sel = 2;
                m.target = ModSheet::target_of(modbus, app_name, label);
                // No input of its own: if the dial states its scale, give it one the shell drives.
                if m.target.is_none() {
                    let scaled = apps[app_idx].1.instrument_settings().iter().any(|st| st.label == *label && value_norm(&st.value).is_some());
                    if scaled {
                        modbus.register(format!("{app_name}: {label}"));
                        m.target = ModSheet::target_of(modbus, app_name, label);
                        if let Some(t) = m.target { gens.push(GenMod { app: app_idx, label: label.clone(), target: t, base: 0.0, prev_v: 0.0, gain: 0.01, last: None, primed: false }); }
                    }
                }
                m.lane = None;
                if let (Some(t), Some(c)) = (m.target, cv) {
                    if let Some((lane, spec)) = apps[c].1.cv_lane_for(t) {
                        if let Some(src) = spec.from { modbus.bind(src, t); }
                        m.lane = Some(lane); m.spec = spec;
                    }
                    else { m.spec = app::CvLaneSpec { shape: "Sine".into(), clock: "x1".into(), target: t, level: 0.3, follow: None, from: None, invert: false }; }
                }
            }
            ModEvent::Row(i) => m.sel = i.min(3),
            ModEvent::Edit(i, d) => {
                if !m.open { continue; }
                m.sel = i.min(3);
                m.edit(i, d, modbus);
                if let (Some(t), Some(c)) = (m.target, cv) {
                    m.spec.target = t;
                    if m.lane.is_none() {
                        apps[c].1.on_enter(); apps[c].1.on_exit();
                        m.lane = apps[c].1.free_cv_lane();
                    }
                    if let Some(lane) = m.lane { apps[c].1.set_cv_lane(lane, &m.spec); }
                    // Tell the source app what it is moving now.
                    modbus.unbind_target(t);
                    if let Some(src) = m.spec.from { modbus.bind(src, t); }
                }
            }
            ModEvent::Remove => {
                if let (Some(lane), Some(c)) = (m.lane, cv) { apps[c].1.clear_cv_lane(lane); }
                if let Some(t) = m.target { modbus.unbind_target(t); }
                m.lane = None;
                m.open = false;
            }
            ModEvent::Close => m.open = false,
        }
    }
    // The sheet.
    ui.set_mod_open(m.open);
    if m.open {
        ui.set_mod_title(format!("MOVE {} OF {}", m.label.to_uppercase(), m.app_name.to_uppercase()).into());
        ui.set_mod_note(if m.target.is_none() { "This dial's value has no scale to move (a name or a unit value), so nothing outside the app can move it.".into() } else if m.lane.is_none() { "Pick a source app with From (Marbles, Tides, Turing...), then which of its outputs. Tap DONE to leave it alone.".into() } else { (if m.spec.from.is_some() { format!("Fed live by {}. Depth sets how far it moves the dial.", modbus.source_label(m.spec.from.unwrap_or(0))) } else { format!("CV Tools lane {} moves it with its own shape; choose From to use another app instead.", m.lane.unwrap_or(0) + 1) }).into() });
        let (rows, values) = m.rows(modbus);
        let strings = |v: Vec<String>| -> slint::ModelRc<slint::SharedString> { Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into() };
        let rows = if m.target.is_some() { rows } else { Vec::new() };
        if changed("mod_rows", &rows) { ui.set_mod_rows(strings(rows)); }
        if changed("mod_values", &values) { ui.set_mod_values(strings(values)); }
        ui.set_mod_sel(m.sel as i32);
    }
    // The rings.
    let names = modbus.names();
    let mut depth = Vec::with_capacity(dials.len());
    let mut now = Vec::with_capacity(dials.len());
    for (label, norm) in dials {
        let want = format!("{app_name}: {label}").to_lowercase();
        let t = names.iter().position(|n| n.to_lowercase() == want);
        let lane = t.and_then(|t| cv.and_then(|c| apps[c].1.cv_lane_for(t)));
        depth.push(lane.as_ref().map(|(_, s)| s.level).unwrap_or(0.0));
        now.push(t.and_then(|t| modbus.peek(t)).map(|v| (norm + v).clamp(0.0, 1.0)).unwrap_or(*norm));
    }
    ui.set_rove_dial_mod(Rc::new(slint::VecModel::from(depth)).into());
    ui.set_rove_dial_mod_now(Rc::new(slint::VecModel::from(now)).into());
}

fn edit_play_dial(app: &mut dyn app::App, dial: i32, delta: i32) -> bool {
    // The dial's label names the setting; an app without a play column
    // (one that builds its Rove screen by hand) is asked for its dials.
    let label = match app.play_column() {
        Some(column) => column.dials.get(dial as usize).map(|d| d.label.clone()),
        None => match app.slint_extra() {
            app::SlintExtra::Rove(r) => r.dials.get(dial as usize).map(|d| d.label.clone()),
            _ => None,
        },
    };
    let Some(label) = label else { return false; };
    let Some(index)=app.instrument_settings().iter().position(|setting|setting.label==label) else { return false; };
    app.adjust_setting(index,delta);
    true
}

fn apply_play_column(ui: &LiveHomeScreen, col: Option<app::PlayColumn>) {
    let Some(c) = col else {
        ui.set_pc_active(false);
        return;
    };
    let strings = |v: Vec<String>| -> slint::ModelRc<slint::SharedString> {
        Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()
    };
    ui.set_pc_active(true);
    ui.set_pc_layer(c.layer.into());
    // A new labels model would rebuild the dials every frame and drop a drag midway.
    let dial_labels: Vec<slint::SharedString> = c.dials.iter().map(|d| d.label.as_str().into()).collect();
    if !model_matches(&ui.get_pc_dial_labels(), &dial_labels) {
        ui.set_pc_dial_labels(Rc::new(slint::VecModel::from(dial_labels)).into());
    }
    ui.set_pc_dial_values(strings(c.dials.iter().map(|d| d.value.clone()).collect()));
    ui.set_pc_dial_norms(Rc::new(slint::VecModel::from(c.dials.iter().map(|d| d.norm).collect::<Vec<_>>())).into());
    ui.set_pc_dial_knobs(Rc::new(slint::VecModel::from(c.dials.iter().map(|d| d.knob as i32).collect::<Vec<_>>())).into());
    ui.set_pc_knob2_extra(c.knob2_extra.into());
    let pad_labels: Vec<slint::SharedString> = c.pad_labels.iter().map(|l| l.as_str().into()).collect();
    if !model_matches(&ui.get_pc_pad_labels(), &pad_labels) {
        ui.set_pc_pad_labels(Rc::new(slint::VecModel::from(pad_labels)).into());
    }
    ui.set_pc_pad_state(Rc::new(slint::VecModel::from(c.pad_state)).into());
    ui.set_pc_stick_x(c.stick[0]);
    ui.set_pc_stick_y(c.stick[1]);
    ui.set_pc_stick_label(c.stick_label.into());
    ui.set_pc_hand_l(c.hands[0]);
    ui.set_pc_hand_r(c.hands[1]);
    let [l, r] = c.hand_labels;
    ui.set_pc_hand_l_label(l.into());
    ui.set_pc_hand_r_label(r.into());
    ui.set_pc_line(c.line.into());
    ui.set_pc_status(c.status.into());
}

/// A trace (-1..1) as the path the Rove screen's graph draws, on a 760 x 160 canvas.
/// The Rove graph panel, one picture per kind of instrument (760x160 canvas):
/// 0 scope line, 1 spectrum bars, 2 concentric rings with a strike marker,
/// 3 grain scatter in a window, 4 filled curve with a pivot, 5 step
/// segments, 6 mirrored envelope, 7 grain cloud (each grain a block placed by
/// position and height, as wide as it is long and as tall as it is loud, over a
/// faint strip of the output). Returns (stroked path, filled path).
/// Every shape is computed from the app's own trace.
fn rove_graph(r: &app::RoveExtra) -> (String, String, String, String) {
    use std::fmt::Write as _;
    let (kind, trace, grains) = (r.graph, r.trace.as_slice(), r.grains.as_slice());
    let mut accent = String::new();
    let mut dim = String::new();
    let n = trace.len();
    if n < 4 && !(8..=60).contains(&kind) {
        return ("M 0 80 L 760 80".into(), String::new(), accent, dim);
    }
    let n = n.max(4);
    let trace: Vec<f32> = if trace.len() < 4 { vec![0.0; 4] } else { trace.to_vec() };
    let trace = trace.as_slice();
    let peak = trace.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let gain = if peak > 0.001 { (0.9 / peak).clamp(1.0, 8.0) } else { 1.0 };
    let at = |f: f32| -> f32 { trace[((f * (n - 1) as f32) as usize).min(n - 1)] * gain };
    let rect = |s: &mut String, x: f32, y: f32, w: f32, h: f32| {
        let _ = write!(s, "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z ", x, y, x + w, y, x + w, y + h, x, y + h);
    };
    let mut stroke = String::new();
    let mut fill = String::new();
    match kind {
        1 => {
            // Spectrum: a DFT of the trace window, one bar per bin.
            const BARS: usize = 40;
            let m = n.min(128);
            let mut mags = [0.0f32; BARS];
            for (k, mag) in mags.iter_mut().enumerate() {
                let bin = (k + 1) as f32 * 0.8;
                let (mut re, mut im) = (0.0f32, 0.0f32);
                for (i, v) in trace.iter().take(m).enumerate() {
                    let a = std::f32::consts::TAU * bin * i as f32 / m as f32;
                    re += v * a.cos();
                    im -= v * a.sin();
                }
                *mag = (re * re + im * im).sqrt() / m as f32;
            }
            let top = mags.iter().fold(1e-4f32, |a, b| a.max(*b));
            for (k, mag) in mags.iter().enumerate() {
                let h = (mag / top).sqrt() * 140.0 * (top * 8.0).min(1.0).max(0.05);
                rect(&mut fill, 8.0 + k as f32 * 18.6, 154.0 - h.max(2.0), 10.0, h.max(2.0));
            }
            stroke.push_str("M 0 154 L 760 154");
        }
        2 => {
            // Rings: three concentric dotted rings, each swelling with its third of the trace.
            for (ring, r0) in [30.0f32, 55.0, 78.0].iter().enumerate() {
                let (a, b) = (ring * n / 3, (ring + 1) * n / 3);
                let e = (trace[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32).sqrt() * gain;
                let r = r0 + e.min(1.0) * 8.0;
                let dots = (std::f32::consts::TAU * r / 15.7) as usize;
                for d in 0..dots {
                    let t = d as f32 / dots as f32 * std::f32::consts::TAU;
                    rect(&mut fill, 380.0 + r * t.cos() - 2.5, 80.0 + r * t.sin() * 0.95 - 2.5, 5.0, 5.0);
                }
            }
            // The strike marker rides the latest sample.
            let level = at(1.0).abs().min(1.0);
            let (cx, cy, rr) = (380.0 + 55.0, 80.0, 5.0 + level * 5.0);
            let _ = write!(fill, "M {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} Z ", cx - rr, cy, cx + rr, cy, cx - rr, cy);
            stroke.push_str("M 380 80 L 435 80");
        }
        3 => {
            // Grains: a scatter of short ticks, and the window they are drawn from.
            let mut energy = 0.0f32;
            for g in 0..60 {
                let f = g as f32 / 59.0;
                let v = at(f);
                energy += v.abs();
                rect(&mut fill, f * 740.0 + 4.0, 80.0 - v.clamp(-1.0, 1.0) * 68.0, 14.0, 3.0);
            }
            let w = (60.0 + energy / 60.0 * 300.0).clamp(60.0, 360.0);
            let (x0, x1) = (380.0 - w / 2.0, 380.0 + w / 2.0);
            let _ = write!(stroke, "M {x0:.1} 6 L {x1:.1} 6 L {x1:.1} 154 L {x0:.1} 154 Z");
        }
        4 => {
            // Filled curve (an envelope or LFO), with a pivot line at its peak.
            let mut peak_i = 0;
            let _ = write!(fill, "M 0 150 ");
            for i in 0..n {
                let x = i as f32 * 760.0 / (n - 1) as f32;
                let y = 150.0 - (trace[i].clamp(-1.0, 1.0) * 0.5 + 0.5) * 140.0;
                if trace[i] > trace[peak_i] { peak_i = i; }
                let _ = write!(fill, "L {x:.1} {y:.1} ");
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let _ = write!(fill, "L 760 150 Z ");
            let px = peak_i as f32 * 760.0 / (n - 1) as f32;
            let _ = write!(stroke, "M {px:.1} 6 L {px:.1} 154");
        }
        5 => {
            // Segments: eight steps, each as tall as its stretch of the output.
            for seg in 0..8 {
                let (a, b) = (seg * n / 8, ((seg + 1) * n / 8).max(seg * n / 8 + 1));
                let m = trace[a..b].iter().sum::<f32>() / (b - a) as f32;
                let h = (m.clamp(0.0, 1.0) * 140.0).max(3.0);
                rect(&mut fill, seg as f32 * 95.0 + 3.0, 154.0 - h, 89.0, h);
            }
            stroke.push_str("M 0 154 L 760 154");
        }
        8 | 9 => {
            // A curve over time (an envelope or a segment chain), the picked part in the accent.
            let pts: Vec<(f32, f32)> = r.curve.iter().map(|p| (p[0] * 760.0, 150.0 - p[1].clamp(0.0, 1.0) * 140.0)).collect();
            for (i, (x, y)) in pts.iter().enumerate() {
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            if kind == 9 && !pts.is_empty() {
                let _ = write!(fill, "M 0 150 ");
                for (x, y) in &pts { let _ = write!(fill, "L {x:.1} {y:.1} "); }
                let _ = write!(fill, "L 760 150 Z ");
            }
            let (h0, h1) = (r.curve_hi[0] * 760.0, r.curve_hi[1] * 760.0);
            if r.curve_hi[1] > r.curve_hi[0] {
                let mut started = false;
                for w in r.curve.windows(2) {
                    let (a, b) = ((w[0][0] * 760.0, 150.0 - w[0][1] * 140.0), (w[1][0] * 760.0, 150.0 - w[1][1] * 140.0));
                    if b.0 >= h0 - 0.5 && a.0 <= h1 + 0.5 {
                        if !started { let _ = write!(accent, "M {:.1} {:.1} ", a.0, a.1); started = true; }
                        let _ = write!(accent, "L {:.1} {:.1} ", b.0, b.1);
                    }
                }
            }
        }
        50 => {
            // Dexed: the six operators' output levels as columns on the left,
            // the output waveform on the right.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let ops = r.curve.len().max(1) as f32;
            let colw = 270.0 / ops;
            for (i, p) in r.curve.iter().enumerate() {
                let bh = (p[1].clamp(0.0, 1.0) * (h - 40.0)).max(2.0);
                rect(&mut fill, 10.0 + i as f32 * colw + 4.0, h - 14.0 - bh, colw - 8.0, bh);
                let _ = write!(dim, "M {:.1} {:.1} L {:.1} {:.1} ", 10.0 + i as f32 * colw + 4.0, h - 14.0, 10.0 + (i as f32 + 1.0) * colw - 4.0, h - 14.0);
            }
            let (x0, x1) = (300.0, w - 10.0);
            for (i, v) in trace.iter().enumerate() {
                let x = x0 + i as f32 * (x1 - x0) / (n - 1) as f32;
                let y = h / 2.0 - (v * gain).clamp(-1.0, 1.0) * (h / 2.0 - 12.0);
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let _ = write!(dim, "M {x0:.1} {:.1} L {x1:.1} {:.1} ", h / 2.0, h / 2.0);
        }
        54 => {
            // Ledger: the pattern grid. One lane per track down the picture,
            // the rows across; a hit as a block sized by its volume, the row
            // playing as a column in the accent; the output faint behind.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let len = r.curve_hi[1].max(1.0);
            let tracks = r.extras.len().max(1) as f32;
            let (cw, ch) = (w / len, (h - 8.0) / tracks);
            for (i, v) in trace.iter().enumerate() {
                let x = i as f32 * w / (n - 1) as f32;
                let y = h / 2.0 - (v * gain).clamp(-1.0, 1.0) * (h / 2.0 - 8.0);
                let _ = write!(dim, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            for (t, lane) in r.extras.iter().enumerate() {
                let y = 4.0 + t as f32 * ch;
                let _ = write!(dim, "M 0 {:.1} L {w:.1} {:.1} ", y + ch, y + ch);
                for (row, v) in lane.iter().enumerate() {
                    if *v <= 0.0 { continue; }
                    let bh = (ch - 4.0) * (0.35 + 0.65 * v.clamp(0.0, 1.0));
                    rect(&mut fill, row as f32 * cw + 1.0, y + ch - 2.0 - bh, (cw - 2.0).max(1.0), bh);
                }
            }
            for b in 0..(len as usize) {
                if b % 4 == 0 { let x = b as f32 * cw; let _ = write!(dim, "M {x:.1} 2 L {x:.1} {:.1} ", h - 2.0); }
            }
            if r.curve_hi[0] >= 0.0 {
                let x = r.curve_hi[0] * cw;
                rect(&mut accent, x, 2.0, cw.max(2.0), h - 4.0);
            }
        }
        55 => {
            // Rev2: the output waveform across the top, the two octaves of
            // keys along the bottom (held keys in the accent).
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (top, mid) = (h - 46.0, (h - 46.0) / 2.0);
            for (i, v) in trace.iter().enumerate() {
                let x = i as f32 * w / (n - 1) as f32;
                let y = mid - (v * gain).clamp(-1.0, 1.0) * (mid - 8.0);
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let _ = write!(dim, "M 0 {mid:.1} L {w:.1} {mid:.1} ");
            // 24 keys from C: 14 white, 10 black.
            let whites = [0, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17, 19, 21, 23];
            let kw = w / 14.0;
            let held = |i: usize| r.curve.get(i).is_some_and(|p| p[1] > 0.5);
            for (wi, &k) in whites.iter().enumerate() {
                let x = wi as f32 * kw;
                if held(k) { rect(&mut accent, x + 1.0, top + 2.0, kw - 2.0, 40.0); } else {
                    let _ = write!(dim, "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z ", x + 1.0, top + 2.0, x + kw - 1.0, top + 2.0, x + kw - 1.0, top + 42.0, x + 1.0, top + 42.0);
                }
            }
            for k in 0..24usize {
                if whites.contains(&k) { continue; }
                let before = whites.iter().filter(|&&wk| wk < k).count() as f32;
                let x = before * kw - kw * 0.3;
                if held(k) { rect(&mut accent, x, top + 2.0, kw * 0.6, 24.0); } else { rect(&mut fill, x, top + 2.0, kw * 0.6, 24.0); }
            }
        }
        51 => {
            // Starlab: the tank's output across the picture, the LFO as a ring
            // on the right (its phase a dot, its value the dot's size), the
            // tank's energy as the ring's fill.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (x0, x1) = (0.0, w - 170.0);
            for (i, v) in trace.iter().enumerate() {
                let x = x0 + i as f32 * (x1 - x0) / (n - 1) as f32;
                let y = h / 2.0 - (v * gain).clamp(-1.0, 1.0) * (h / 2.0 - 12.0);
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let _ = write!(dim, "M {x0:.1} {:.1} L {x1:.1} {:.1} ", h / 2.0, h / 2.0);
            let (cx, cy) = (w - 85.0, h / 2.0);
            let ring = |s: &mut String, rr: f32| {
                let _ = write!(s, "M {:.1} {cy:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {cy:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {cy:.1} Z ", cx - rr, cx + rr, cx - rr);
            };
            let rmax = h / 2.0 - 14.0;
            ring(&mut dim, rmax);
            let energy = r.extras.first().and_then(|e| e.first()).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            if energy > 0.01 { ring(&mut fill, rmax * energy.sqrt()); }
            let a = r.curve_hi[0].rem_euclid(1.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let (px, py) = (cx + rmax * a.cos(), cy + rmax * a.sin());
            let pr = 4.0 + r.curve_hi[1].abs().clamp(0.0, 1.0) * 5.0;
            let _ = write!(accent, "M {:.1} {py:.1} A {pr:.1} {pr:.1} 0 1 0 {:.1} {py:.1} A {pr:.1} {pr:.1} 0 1 0 {:.1} {py:.1} Z ", px - pr, px + pr, px - pr);
        }
        52 => {
            // Vistas: the four layers' levels as rows on the left, the last
            // six chords as note dots on the right (newest at the right edge),
            // the progress through the chord as a line under them.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let rows = r.curve.len().max(1) as f32;
            let rh = (h - 24.0) / rows;
            for (i, p) in r.curve.iter().enumerate() {
                let y = 12.0 + i as f32 * rh;
                let _ = write!(dim, "M 8 {:.1} L 260 {:.1} ", y + rh - 6.0, y + rh - 6.0);
                rect(&mut fill, 8.0, y + 4.0, 252.0 * p[1].clamp(0.0, 1.0), rh - 10.0);
            }
            let (x0, x1) = (300.0, w - 12.0);
            let _ = write!(dim, "M {x0:.1} 12 L {x0:.1} {:.1} ", h - 12.0);
            for g in grains {
                let x = x1 - g[0] * (x1 - x0) / 6.0;
                let y = h - 12.0 - ((g[1] - 36.0) / 48.0).clamp(0.0, 1.0) * (h - 24.0);
                let rr = if g[0] < 0.5 { 5.0 } else { 3.5 };
                let _ = write!(if g[0] < 0.5 { &mut accent } else { &mut fill }, "M {:.1} {y:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {y:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {y:.1} Z ", x - rr, x + rr, x - rr);
            }
            let px = x0 + r.curve_hi[0].clamp(0.0, 1.0) * (x1 - x0);
            let _ = write!(stroke, "M {x0:.1} {:.1} L {px:.1} {:.1} ", h - 4.0, h - 4.0);
        }
        53 => {
            // Natural Gate: two lanes, one per channel: the envelope's history
            // as a filled curve, the gate's opening now as a bar at the right,
            // a hit as a flash.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let lane_h = (h - 12.0) / 2.0;
            let flash = r.grains.first().copied().unwrap_or([0.0; 4]);
            let lanes: Vec<&Vec<f32>> = std::iter::once(&r.trace).chain(r.extras.iter()).collect();
            for (c, env) in lanes.iter().enumerate().take(2) {
                let top = 4.0 + c as f32 * (lane_h + 4.0);
                let base = top + lane_h - 4.0;
                let x1 = w - 40.0;
                let _ = write!(dim, "M 0 {base:.1} L {x1:.1} {base:.1} ");
                if env.len() >= 2 {
                    let _ = write!(fill, "M 0 {base:.1} ");
                    for (i, v) in env.iter().enumerate() {
                        let x = i as f32 * x1 / (env.len() - 1) as f32;
                        let _ = write!(fill, "L {x:.1} {:.1} ", base - v.clamp(0.0, 1.0) * (lane_h - 8.0));
                    }
                    let _ = write!(fill, "L {x1:.1} {base:.1} Z ");
                }
                let open = r.curve_hi[c].clamp(0.0, 1.0);
                let _ = write!(dim, "M {:.1} {top:.1} L {:.1} {base:.1} L {:.1} {base:.1} L {:.1} {top:.1} Z ", w - 30.0, w - 30.0, w - 10.0, w - 10.0);
                rect(&mut fill, w - 30.0, base - open * (lane_h - 4.0), 20.0, open * (lane_h - 4.0));
                if flash[1 + c * 2] > 0.5 { rect(&mut accent, w - 30.0, top, 20.0, lane_h - 4.0); }
            }
        }
        10 => {
            // Level bars, one row per value (two channels, or a vocoder's bands as columns).
            let vals: Vec<f32> = r.curve.iter().map(|p| p[1]).collect();
            if vals.len() > 4 {
                let w = 744.0 / vals.len() as f32;
                for (i, v) in vals.iter().enumerate() {
                    let h = (v.clamp(0.0, 1.0) * 140.0).max(2.0);
                    rect(&mut fill, 8.0 + i as f32 * w + 2.0, 154.0 - h, w - 4.0, h);
                }
                stroke.push_str("M 0 154 L 760 154");
            } else {
                let rows = vals.len().max(1);
                let rh = 120.0 / rows as f32;
                for (i, v) in vals.iter().enumerate() {
                    let y = 26.0 + i as f32 * (rh + 10.0);
                    let _ = write!(stroke, "M 8 {y:.1} L 752 {y:.1} L 752 {:.1} L 8 {:.1} Z ", y + rh - 10.0, y + rh - 10.0);
                    rect(&mut fill, 8.0, y, 744.0 * v.clamp(0.0, 1.0), rh - 10.0);
                }
            }
        }
        7 => {
            for (i, v) in trace.iter().enumerate() {
                let x = i as f32 * 760.0 / (n - 1) as f32;
                let y = 150.0 - (v * gain).abs().min(1.0) * 18.0;
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            for g in grains {
                let w = 6.0 + g[2] * 70.0;
                let h = 3.0 + g[3] * 14.0;
                rect(&mut fill, 8.0 + g[0] * (744.0 - w), 8.0 + g[1] * 116.0 - h / 2.0, w, h);
            }
        }
        41 => {
            // Studio: eight track lanes. Each take as a mirrored envelope (filled;
            // dim when silenced), an armed lane's ● and the chosen lane's bracket
            // at the left, the beat grid faint, the head in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let lanes = r.extras.len().max(1);
            let lane_h = (h - 8.0) / lanes as f32;
            let (x0, x1) = (28.0, 756.0);
            let dot = |s: &mut String, x: f32, y: f32, rad: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} Z ", x - rad, y, x + rad, y, x - rad, y);
            };
            let bars_hint = r.tag_right.split("BPM \u{B7} ").nth(1).and_then(|t| t.split(' ').next()).and_then(|b| b.parse::<usize>().ok()).unwrap_or(4);
            for b in 0..bars_hint * 4 {
                let x = x0 + (x1 - x0) * b as f32 / (bars_hint * 4) as f32;
                let _ = write!(dim, "M {x:.1} 4 L {x:.1} {:.1} ", h - 4.0);
            }
            for (i, take) in r.extras.iter().enumerate() {
                let yc = 4.0 + lane_h * (i as f32 + 0.5);
                let bits = r.curve.get(i).map(|p| p[0] as u32).unwrap_or(0);
                let (armed, silenced, sourced) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
                let _ = write!(dim, "M {x0:.1} {yc:.1} L {x1:.1} {yc:.1} ");
                let m = take.len().max(2);
                let amp = lane_h * 0.46;
                let target = if silenced { &mut dim } else { &mut fill };
                let _ = write!(target, "M {x0:.1} {yc:.1} ");
                for (k, v) in take.iter().enumerate() { let _ = write!(target, "L {:.1} {:.1} ", x0 + (x1 - x0) * k as f32 / (m - 1) as f32, yc - v.clamp(0.0, 1.0) * amp); }
                for (k, v) in take.iter().enumerate().rev() { let _ = write!(target, "L {:.1} {:.1} ", x0 + (x1 - x0) * k as f32 / (m - 1) as f32, yc + v.clamp(0.0, 1.0) * amp); }
                target.push_str("Z ");
                if armed { dot(&mut accent, 14.0, yc, 4.5); } else if sourced { dot(&mut stroke, 14.0, yc, 3.0); } else { dot(&mut dim, 14.0, yc, 2.5); }
                if r.curve_hi[1] as usize == i {
                    let _ = write!(accent, "M 3 {:.1} L 3 {:.1} ", yc - lane_h * 0.42, yc + lane_h * 0.42);
                }
                // The live meter at the right edge.
                let peak = r.curve.get(i).map(|p| p[1]).unwrap_or(0.0);
                if peak > 0.01 { rect(&mut fill, x1 + 1.0, yc - peak * amp, 3.0, peak * amp * 2.0); }
            }
            if r.curve_hi[0] >= 0.0 {
                let x = x0 + (x1 - x0) * r.curve_hi[0].clamp(0.0, 1.0);
                let _ = write!(accent, "M {x:.1} 2 L {x:.1} {:.1} ", h - 2.0);
            }
        }
        40 => {
            // Wisp: the XY field. One line per note across the span, the ones
            // on the scale bright, the finger as a ring in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            for p in &r.curve {
                let x = p[0] * w;
                let _ = write!(if p[1] > 0.5 { &mut stroke } else { &mut dim }, "M {x:.1} 0 L {x:.1} {h:.1} ");
            }
            if r.curve_hi[0] >= 0.0 {
                let (x, y) = (r.curve_hi[0] * w, (1.0 - r.curve_hi[1]) * h);
                let _ = write!(accent, "M {:.1} {y:.1} A 14 14 0 1 0 {:.1} {y:.1} A 14 14 0 1 0 {:.1} {y:.1} Z ", x - 14.0, x + 14.0, x - 14.0);
                let _ = write!(dim, "M 0 {y:.1} L {w:.1} {y:.1} ");
            }
        }
        39 => {
            // Chordsmith: three octaves of keys (C2..B4), the chord's notes
            // filled, its root in the accent.
            const LOW: i32 = 36;
            let white = |n: i32| !matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            let mut wx = 0;
            let mut key_x = std::collections::HashMap::new();
            for n in LOW..LOW + 36 {
                if white(n) { key_x.insert(n, wx as f32 * 36.0); wx += 1; }
            }
            let lit: Vec<i32> = r.curve.iter().map(|p| p[0] as i32).collect();
            let root = r.curve_hi[0] as i32;
            // White keys first, then the black ones over them.
            let (top, bottom, black_bottom) = (28.0, 152.0, 104.0);
            for n in LOW..LOW + 36 {
                if !white(n) { continue; }
                let x = key_x[&n] + 2.0;
                if lit.contains(&n) { rect(&mut fill, x, top, 32.0, bottom - top); }
                if root == n { let _ = write!(accent, "M {x:.1} {bottom:.1} L {:.1} {bottom:.1} ", x + 32.0); }
                let _ = write!(dim, "M {x:.1} {top:.1} L {x:.1} {bottom:.1} L {:.1} {bottom:.1} L {:.1} {top:.1} Z ", x + 32.0, x + 32.0);
            }
            // Black keys: hatched dark, solid when lit.
            for n in LOW..LOW + 36 {
                if white(n) { continue; }
                let x = key_x[&(n - 1)] + 26.0;
                if lit.contains(&n) {
                    rect(&mut fill, x, top, 20.0, black_bottom - top);
                } else {
                    for k in 0..7 { let kx = x + 1.5 + k as f32 * 2.9; let _ = write!(dim, "M {kx:.1} {top:.1} L {kx:.1} {black_bottom:.1} "); }
                }
                let _ = write!(stroke, "M {x:.1} {top:.1} L {x:.1} {black_bottom:.1} L {:.1} {black_bottom:.1} L {:.1} {top:.1} Z ", x + 20.0, x + 20.0);
                if root == n { let _ = write!(accent, "M {x:.1} {black_bottom:.1} L {:.1} {black_bottom:.1} ", x + 20.0); }
            }
        }
        34 => {
            // Nebula: the arena. Wells as rings (active ones solid, the one that
            // just fired in the accent), particles as dots sized by speed.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (cx, cy, rad) = (w / 2.0, h / 2.0, w.min(h) / 2.0 - 10.0);
            let ring = |s: &mut String, x: f32, y: f32, rr: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} Z ", x - rr, y, x + rr, y, x - rr, y);
            };
            ring(&mut dim, cx, cy, rad);
            for w in &r.extras {
                if w.len() < 4 { continue; }
                let (x, y) = (cx + w[0] * rad, cy + w[1] * rad);
                if w[3] > 0.5 { ring(&mut accent, x, y, 10.0); } else if w[2] > 0.5 { ring(&mut stroke, x, y, 9.0); } else { ring(&mut dim, x, y, 7.0); }
            }
            for g in grains {
                let (x, y) = (cx + g[0] * rad, cy + g[1] * rad);
                let rr = 1.5 + g[2] * 3.0;
                ring(&mut fill, x, y, rr);
            }
        }
        35 => {
            // Singularity: the chaos value's spiral path, its newest point in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (cx, cy, sc) = (w / 2.0, h / 2.0, w.min(h) / 2.0 - 10.0);
            let pts: Vec<(f32, f32)> = r.curve.iter().map(|p| (cx + p[0] * sc, cy + p[1] * sc)).collect();
            for (i, (x, y)) in pts.iter().enumerate() {
                let _ = write!(if i + 1 == pts.len() { &mut stroke } else { &mut dim }, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            if let Some(&(x, y)) = pts.last() {
                let _ = write!(accent, "M {:.1} {y:.1} A 6 6 0 1 0 {:.1} {y:.1} A 6 6 0 1 0 {:.1} {y:.1} Z ", x - 6.0, x + 6.0, x - 6.0);
            }
            let _ = write!(dim, "M {cx:.1} {:.1} L {cx:.1} {:.1} M {:.1} {cy:.1} L {:.1} {cy:.1} ", cy - sc, cy + sc, cx - sc, cx + sc);
        }
        36 => {
            // Turing Machine: the register as a ring of bits (set bits filled,
            // the loop's bits bright, the rest faint), the write point in the
            // accent, the pulse as a flash in the middle.
            let dot = |s: &mut String, x: f32, y: f32, rr: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} Z ", x - rr, y, x + rr, y, x - rr, y);
            };
            let len = r.curve_hi[0].max(1.0);
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (cx, cy, rad) = ((w - 60.0) / 2.0, h / 2.0, (w - 60.0).min(h) / 2.0 - 18.0);
            for p in &r.curve {
                let i = p[0];
                let a = std::f32::consts::TAU * i / 16.0 - std::f32::consts::FRAC_PI_2;
                let (x, y) = (cx + rad * a.cos(), cy + rad * a.sin());
                let in_loop = i < len;
                if p[1] > 0.5 { dot(if in_loop { &mut fill } else { &mut dim }, x, y, if in_loop { 7.0 } else { 4.0 }); } else { dot(if in_loop { &mut stroke } else { &mut dim }, x, y, if in_loop { 5.0 } else { 2.5 }); }
            }
            let a = std::f32::consts::TAU * r.curve_hi[1] / 16.0 - std::f32::consts::FRAC_PI_2;
            dot(&mut accent, cx + (rad + 14.0) * a.cos(), cy + (rad + 14.0) * a.sin(), 3.0);
            if let Some(e) = r.extras.first() {
                if e.get(1).copied().unwrap_or(0.0) > 0.5 { dot(&mut fill, cx, cy, 10.0); } else { dot(&mut dim, cx, cy, 10.0); }
                // The CV as a bar on the right, the keep probability on the left.
                let cv = e.first().copied().unwrap_or(0.0);
                let (bx, bh) = (w - 60.0, h - 20.0);
                rect(&mut fill, bx, h - 10.0 - cv * bh, 14.0, cv * bh);
                let _ = write!(dim, "M {bx:.1} 10 L {bx:.1} {:.1} L {:.1} {:.1} L {:.1} 10 Z ", h - 10.0, bx + 14.0, h - 10.0, bx + 14.0);
            }
        }
        37 => {
            // Vector Filter: the response as set, filled; the cutoff in the
            // accent; the output's waveform faint behind.
            for (i, v) in trace.iter().enumerate() {
                let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, i as f32 * 760.0 / (n - 1) as f32, 80.0 - (v * gain).clamp(-1.0, 1.0) * 60.0);
            }
            let pts: Vec<(f32, f32)> = r.curve.iter().map(|p| (p[0] * 760.0, 152.0 - p[1] * 140.0)).collect();
            if !pts.is_empty() {
                let _ = write!(fill, "M 0 152 ");
                for (x, y) in &pts { let _ = write!(fill, "L {x:.1} {y:.1} "); }
                let _ = write!(fill, "L 760 152 Z ");
                for (i, (x, y)) in pts.iter().enumerate() { let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" }); }
            }
            if r.curve_hi[0] >= 0.0 {
                let px = r.curve_hi[0].clamp(0.0, 1.0) * 760.0;
                let _ = write!(accent, "M {px:.1} 6 L {px:.1} 154 ");
            }
        }
        38 => {
            // Anemone: the shape's ring with its trigger dots, the note dots at
            // their orbits inside; whatever just fired in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (cx, cy, rad) = (w / 2.0, h / 2.0, w.min(h) / 2.0 - 10.0);
            let dot = |s: &mut String, x: f32, y: f32, rr: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} Z ", x - rr, y, x + rr, y, x - rr, y);
            };
            dot(&mut dim, cx, cy, rad);
            for g in grains {
                let (x, y) = (cx + g[0] * rad, cy + g[1] * rad);
                if g[2] > 0.0 {
                    // Outer trigger: solid when active, outlined when not.
                    if g[3] > 0.5 { dot(&mut accent, x, y, 6.0); } else if g[2] > 0.75 { dot(&mut fill, x, y, 5.0); } else { dot(&mut stroke, x, y, 4.0); }
                } else {
                    let frac = -g[2];
                    dot(&mut dim, cx, cy, rad * frac);
                    if g[3] > 0.5 { dot(&mut accent, x, y, 5.0); } else { dot(&mut fill, x, y, 3.5); }
                }
            }
        }
        31 => {
            // Orbit: the 16 pads around an orbit, a gate lit as a filled dot, the
            // beat in the accent; the output faint behind it.
            // Round: the orbit is a circle, as big as the picture allows.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let rr = w.min(h) / 2.0 - 14.0;
            let (cx, cy, rx, ry) = (w / 2.0, h / 2.0, rr, rr);
            let dot = |s: &mut String, x: f32, y: f32, rad: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} Z ", x - rad, y, x + rad, y, x - rad, y);
            };
            for (i, v) in trace.iter().enumerate() {
                let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, i as f32 * w / (n - 1) as f32, cy - (v * gain).clamp(-1.0, 1.0) * ry * 0.5);
            }
            let _ = write!(stroke, "M {:.1} {:.1} A {rx:.1} {ry:.1} 0 1 0 {:.1} {:.1} A {rx:.1} {ry:.1} 0 1 0 {:.1} {:.1} ", cx - rx, cy, cx + rx, cy, cx - rx, cy);
            let at = |i: f32| { let a = std::f32::consts::TAU * i / 16.0 - std::f32::consts::FRAC_PI_2; (cx + rx * a.cos(), cy + ry * a.sin()) };
            for p in &r.curve {
                let (x, y) = at(p[0]);
                if p[1] > 0.5 { dot(&mut fill, x, y, 6.0); } else { dot(&mut stroke, x, y, 3.5); }
            }
            if r.curve_hi[0] >= 0.0 {
                let (x, y) = at(r.curve_hi[0] * 16.0);
                dot(&mut accent, x, y, 8.0);
            }
        }
        32 => {
            // Swarm: each voice as a dot at its pitch (left low, right high),
            // rising and falling with its own phase; the output faint behind.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            for (i, v) in trace.iter().enumerate() {
                let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, i as f32 * 760.0 / (n - 1) as f32, h / 2.0 - (v * gain).clamp(-1.0, 1.0) * h * 0.25);
            }
            for p in &r.curve {
                let (x, y) = (20.0 + p[0] * 720.0, h * 0.5 - (p[1] * std::f32::consts::TAU).sin() * h * 0.32);
                let _ = write!(fill, "M {:.1} {:.1} A 5 5 0 1 0 {:.1} {:.1} A 5 5 0 1 0 {:.1} {:.1} Z ", x - 5.0, y, x + 5.0, y, x - 5.0, y);
                let _ = write!(stroke, "M {x:.1} {:.1} L {x:.1} {:.1} ", y + 7.0, h - 6.0);
            }
        }
        33 => {
            // A take: its envelope, mirrored, with the trim points or the record head.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let mid = h / 2.0;
            if r.curve.is_empty() {
                let _ = write!(dim, "M 0 {mid:.1} L 760 {mid:.1} ");
            }
            let _ = write!(fill, "M 0 {mid:.1} ");
            for p in &r.curve { let _ = write!(fill, "L {:.1} {:.1} ", p[0] * 760.0, mid - p[1] * (mid - 8.0)); }
            for p in r.curve.iter().rev() { let _ = write!(fill, "L {:.1} {:.1} ", p[0] * 760.0, mid + p[1] * (mid - 8.0)); }
            fill.push_str("Z ");
            for x in r.curve_hi {
                if x >= 0.0 {
                    let px = x.clamp(0.0, 1.0) * 760.0;
                    let _ = write!(accent, "M {px:.1} 4 L {px:.1} {:.1} ", h - 4.0);
                }
            }
        }
        30 => {
            // An app's own geometry (collection_visuals.rs): seven floats per
            // segment, in 0..1, bright ones as the trace, faint ones dim, with
            // any marked x positions (trim points, a record head) in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            if let Some(lines) = r.extras.first() {
                for seg in lines.chunks_exact(7) {
                    let target = if seg[4] >= 0.55 { &mut stroke } else { &mut dim };
                    let _ = write!(target, "M {:.1} {:.1} L {:.1} {:.1} ", seg[0] * 760.0, seg[1] * h, seg[2] * 760.0, seg[3] * h);
                }
            }
            for x in r.curve_hi {
                if x >= 0.0 {
                    let px = x.clamp(0.0, 1.0) * 760.0;
                    let _ = write!(accent, "M {px:.1} 4 L {px:.1} {:.1} ", h - 4.0);
                }
            }
        }
        12 => {
            // Braids: one cycle of the waveform, bold, over its spectrum as dim bars.
            if let Some(spec) = r.extras.first() {
                let w = 744.0 / spec.len().max(1) as f32;
                for (i, v) in spec.iter().enumerate() {
                    let h = (v.clamp(0.0, 1.0) * 140.0).max(1.5);
                    rect(&mut fill, 8.0 + i as f32 * w + 1.5, 152.0 - h, w - 3.0, h);
                }
            }
            for (i, p) in r.curve.iter().enumerate() {
                let _ = write!(stroke, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, p[0] * 760.0, 80.0 - p[1].clamp(-1.0, 1.0) * 66.0);
            }
            dim.push_str("M 0 80 L 760 80");
        }
        13 => {
            // Rings: three dotted rings (low, mid, high of the output), their dots
            // as big as that band is loud; the exciter position on the horizontal;
            // one dot per voice below.
            dim.push_str("M 0 80 L 760 80 M 380 0 L 380 160 ");
            let dot = |s: &mut String, x: f32, y: f32, rad: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} Z ", x - rad, y, x + rad, y, x - rad, y);
            };
            for (ring, radius) in [30.0f32, 55.0, 78.0].iter().enumerate() {
                let energy = r.curve.get(ring).map(|p| p[1]).unwrap_or(0.0).clamp(0.0, 1.0);
                let count = 12 + ring * 6;
                for k in 0..count {
                    let a = std::f32::consts::TAU * k as f32 / count as f32;
                    let (x, y) = (380.0 + radius * a.cos(), 80.0 + radius * a.sin());
                    dot(&mut fill, x, y, 1.2 + energy * 3.3);
                }
            }
            let pos = r.curve_hi[0].clamp(0.0, 1.0);
            let px = 380.0 + 25.0 + pos * 60.0;
            let _ = write!(accent, "M 380 80 L {px:.1} 80 ");
            dot(&mut accent, px, 80.0, 5.0);
        }
        14 => {
            // Elements: the string's first three modes as standing waves, each as
            // loud as that harmonic is now, their sum bold, the pick at POSITION.
            let amps: Vec<f32> = r.curve.iter().map(|p| p[1].clamp(0.0, 1.0)).collect();
            let scale = [52.0f32, 30.0, 18.0];
            dim.push_str("M 0 80 L 760 80 ");
            rect(&mut fill, 0.0, 58.0, 6.0, 44.0);
            rect(&mut fill, 754.0, 58.0, 6.0, 44.0);
            for (k, a) in amps.iter().enumerate().take(3) {
                for i in 0..=96 {
                    let x = i as f32 * 760.0 / 96.0;
                    let y = 80.0 - a * scale[k] * ((k + 1) as f32 * std::f32::consts::PI * x / 760.0).sin();
                    let _ = write!(dim, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
                }
            }
            for i in 0..=96 {
                let x = i as f32 * 760.0 / 96.0;
                let y = 80.0 - amps.iter().enumerate().take(3).map(|(k, a)| a * scale[k] * ((k + 1) as f32 * std::f32::consts::PI * x / 760.0).sin()).sum::<f32>();
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let px = 6.0 + r.curve_hi[0].clamp(0.0, 1.0) * 748.0;
            let _ = write!(accent, "M {px:.1} 8 L {px:.1} 152 ");
        }
        15 => {
            // Marbles: X1-X3 as dots at the voltage each step landed on (three
            // bands), the T gates as ticks underneath, Y as a faint line.
            let lanes = &r.extras;
            let m = lanes.first().map(|l| l.len()).unwrap_or(0).max(2);
            let x_of = |i: usize| i as f32 * 760.0 / (m - 1) as f32;
            for band in 0..3 {
                let top = 6.0 + band as f32 * 40.0;
                let _ = write!(dim, "M 0 {:.1} L 760 {:.1} ", top + 36.0, top + 36.0);
                if let Some(lane) = lanes.get(3 + band) {
                    let mut prev = f32::NAN;
                    for (i, v) in lane.iter().enumerate() {
                        if (v - prev).abs() > 0.002 || i + 1 == lane.len() {
                            rect(&mut fill, x_of(i) - 2.5, top + 36.0 - v.clamp(0.0, 1.0) * 32.0 - 2.5, 5.0, 5.0);
                        }
                        prev = *v;
                    }
                }
            }
            for t in 0..3 {
                if let Some(lane) = lanes.get(t) {
                    for (i, v) in lane.iter().enumerate() {
                        if *v > 0.5 {
                            rect(&mut fill, x_of(i) - 0.5, 130.0 + t as f32 * 8.0, 1.5, 6.0);
                        }
                    }
                }
            }
            if let Some(y) = lanes.get(6) {
                for (i, v) in y.iter().enumerate() {
                    let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, x_of(i), 154.0 - v.clamp(0.0, 1.0) * 28.0);
                }
            }
        }
        16 => {
            // Peaks: channel A above the line and B below it, both filled.
            let lanes = &r.extras;
            dim.push_str("M 0 80 L 760 80 ");
            for (ch, lane) in lanes.iter().enumerate().take(2) {
                let m = lane.len().max(2);
                let sign = if ch == 0 { -1.0 } else { 1.0 };
                let target = if ch == 0 { &mut fill } else { &mut stroke };
                let _ = write!(target, "M 0 80 ");
                for (i, v) in lane.iter().enumerate() {
                    let _ = write!(target, "L {:.1} {:.1} ", i as f32 * 760.0 / (m - 1) as f32, 80.0 + sign * v.clamp(0.0, 1.0) * 70.0);
                }
                let _ = write!(target, "L 760 80 Z ");
            }
        }
        11 => {
            // Every CV lane on one fixed -1..1 scale: the chosen lane bright, the
            // others dim behind it, and the drawn curve (if any) in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (mid, amp) = (h / 2.0, h / 2.0 - 10.0);
            let line = |s: &mut String, pts: &[f32]| {
                let m = pts.len().max(2);
                for (i, v) in pts.iter().enumerate() {
                    let x = i as f32 * w / (m - 1) as f32;
                    let y = mid - v.clamp(-1.0, 1.0) * amp;
                    let _ = write!(s, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
                }
            };
            for extra in &r.extras {
                if extra.len() >= 2 { line(&mut dim, extra); }
            }
            if r.trace.len() >= 2 { line(&mut stroke, &r.trace); }
            let _ = write!(stroke, "M 0 {mid:.1} L {w:.1} {mid:.1} ");
            for (i, p) in r.curve.iter().enumerate() {
                let (x, y) = (p[0] * w, h - 10.0 - p[1].clamp(0.0, 1.0) * (h - 20.0));
                let _ = write!(accent, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
                if (p[0] - r.curve_hi[0]).abs() < 0.001 { rect(&mut fill, x - 4.0, y - 4.0, 8.0, 8.0); }
            }
        }
        6 => {
            // Mirrored envelope: the output's size, either side of the centre line.
            for b in 0..60 {
                let h = (at(b as f32 / 59.0).abs() * 68.0).clamp(1.5, 76.0);
                rect(&mut fill, b as f32 * 12.6 + 3.0, 80.0 - h, 8.0, h * 2.0);
            }
        }
        _ => {
            let (mid, amp) = if r.picture_height > 160 { (r.picture_height as f32 / 2.0, r.picture_height as f32 * 0.44) } else { (80.0, 70.0) };
            for (i, v) in trace.iter().enumerate() {
                let x = i as f32 * 760.0 / (n - 1) as f32;
                let y = mid - (v * gain).clamp(-1.0, 1.0) * amp;
                let _ = write!(stroke, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, x, y);
            }
            // Secondary traces (a cross-modulator's two inputs), dimmer, on the same scale.
            let all = r.extras.iter().flatten().fold(peak, |m, v| m.max(v.abs()));
            let g2 = if all > 0.001 { (0.9 / all).clamp(0.5, 8.0) } else { 1.0 };
            for extra in &r.extras {
                for (i, v) in extra.iter().enumerate() {
                    let x = i as f32 * 760.0 / (extra.len().max(2) - 1) as f32;
                    let y = 80.0 - (v * g2).clamp(-1.0, 1.0) * 70.0;
                    let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, x, y);
                }
            }
        }
    }
    (stroke, fill, accent, dim)
}

fn apply_instrument_visual(ui: &LiveHomeScreen, extra: app::SlintExtra) {
    ui.global::<ShowcaseStyle>().set_enabled(matches!(ui.get_active_app_name().as_str(),"Beads"|"Anemone"|"Wisp"|"Umbra"|"Chop"|"Chordsmith"|"Clouds"|"Constellation"|"Dexed"|"Dream"|"Nebula"|"Norns"|"O&C"|"O&C 2"|"O&C 3"|"O&C 4"|"Orbit"|"Plaits"|"Pulsar"|"Radio"|"Scope"|"Sorter"|"Timbre Map"|"Teletype"|"Turing Machine"|"Vector Filter"|"Vistas"|"Voltage"));
            match extra {
                app::SlintExtra::Studio(s)=>{
                    ui.set_active_kind(46);ui.set_studio_kind(s.kind);ui.set_studio_title(s.title.into());ui.set_studio_subtitle(s.subtitle.into());ui.set_studio_detail(s.detail.into());
                    let strings=|v:Vec<String>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
                    let floats=|v:Vec<f32>|->slint::ModelRc<f32>{Rc::new(slint::VecModel::from(v)).into()};
                    ui.set_studio_labels(strings(s.labels));ui.set_studio_values(strings(s.values));ui.set_studio_levels(floats(s.levels));ui.set_studio_wave(floats(s.wave));ui.set_studio_points(floats(s.points));ui.set_studio_progress(s.progress);ui.set_studio_peak(s.peak);
                },
                app::SlintExtra::Plaits(p) => {
                    ui.set_active_kind(1);
                    ui.set_plaits_engine_name(p.engine_name.into());
                    ui.set_plaits_engine_bank(p.engine_bank as i32);
                    ui.set_plaits_engine_led(p.engine_led as i32);
                    ui.set_plaits_analyzer_kind(p.analyzer_kind as i32);
                    ui.set_plaits_analyzer_name(p.analyzer_name.into());
                    ui.set_plaits_spectrum(Rc::new(slint::VecModel::from(p.spectrum)).into());
                    ui.set_plaits_waveform_mid_x(Rc::new(slint::VecModel::from(p.waveform.mid_x)).into());
                    ui.set_plaits_waveform_mid_y(Rc::new(slint::VecModel::from(p.waveform.mid_y)).into());
                    ui.set_plaits_waveform_length(Rc::new(slint::VecModel::from(p.waveform.length)).into());
                    ui.set_plaits_waveform_angle(Rc::new(slint::VecModel::from(p.waveform.angle_deg)).into());
                    ui.set_plaits_peak_level(p.peak_level);
                    ui.set_plaits_rms_level(p.rms_level);
                    ui.set_plaits_pitch_name(p.pitch_name.into());
                }
                app::SlintExtra::Voltage(v) => {
                    ui.set_active_kind(2);
                    ui.set_voltage_preset(v.preset.into());
                    ui.set_voltage_oscillator_mid_x(Rc::new(slint::VecModel::from(v.oscillator.mid_x)).into());
                    ui.set_voltage_oscillator_mid_y(Rc::new(slint::VecModel::from(v.oscillator.mid_y)).into());
                    ui.set_voltage_oscillator_length(Rc::new(slint::VecModel::from(v.oscillator.length)).into());
                    ui.set_voltage_oscillator_angle(Rc::new(slint::VecModel::from(v.oscillator.angle_deg)).into());
                    ui.set_voltage_filter_mid_x(Rc::new(slint::VecModel::from(v.filter.mid_x)).into());
                    ui.set_voltage_filter_mid_y(Rc::new(slint::VecModel::from(v.filter.mid_y)).into());
                    ui.set_voltage_filter_length(Rc::new(slint::VecModel::from(v.filter.length)).into());
                    ui.set_voltage_filter_angle(Rc::new(slint::VecModel::from(v.filter.angle_deg)).into());
                    ui.set_voltage_filter_cutoff_frac(v.filter_cutoff_frac);
                    ui.set_voltage_filter_has_swept(v.filter_swept_frac.is_some());
                    ui.set_voltage_filter_swept_frac(v.filter_swept_frac.unwrap_or(0.0));
                    ui.set_voltage_amp_env_mid_x(Rc::new(slint::VecModel::from(v.amp_env.mid_x)).into());
                    ui.set_voltage_amp_env_mid_y(Rc::new(slint::VecModel::from(v.amp_env.mid_y)).into());
                    ui.set_voltage_amp_env_length(Rc::new(slint::VecModel::from(v.amp_env.length)).into());
                    ui.set_voltage_amp_env_angle(Rc::new(slint::VecModel::from(v.amp_env.angle_deg)).into());
                    ui.set_voltage_lfo_mid_x(Rc::new(slint::VecModel::from(v.lfo.mid_x)).into());
                    ui.set_voltage_lfo_mid_y(Rc::new(slint::VecModel::from(v.lfo.mid_y)).into());
                    ui.set_voltage_lfo_length(Rc::new(slint::VecModel::from(v.lfo.length)).into());
                    ui.set_voltage_lfo_angle(Rc::new(slint::VecModel::from(v.lfo.angle_deg)).into());
                }
                app::SlintExtra::Analyzer(a) => {
                    ui.set_active_kind(3);
                    ui.set_analyzer_kind(a.analyzer_kind as i32);
                    ui.set_analyzer_name(a.analyzer_name.into());
                    ui.set_analyzer_spectrum(Rc::new(slint::VecModel::from(a.spectrum)).into());
                    ui.set_analyzer_waveform_mid_x(Rc::new(slint::VecModel::from(a.waveform.mid_x)).into());
                    ui.set_analyzer_waveform_mid_y(Rc::new(slint::VecModel::from(a.waveform.mid_y)).into());
                    ui.set_analyzer_waveform_length(Rc::new(slint::VecModel::from(a.waveform.length)).into());
                    ui.set_analyzer_waveform_angle(Rc::new(slint::VecModel::from(a.waveform.angle_deg)).into());
                    ui.set_analyzer_peak_level(a.peak_level);
                    ui.set_analyzer_rms_level(a.rms_level);
                    ui.set_analyzer_pitch_name(a.pitch_name.into());
                }
                app::SlintExtra::Cascade(c) => {
                    ui.set_active_kind(4);
                    ui.set_cascade_algorithm_name(c.algorithm_name.into());
                    ui.set_cascade_carriers(Rc::new(slint::VecModel::from(c.carriers)).into());
                    ui.set_cascade_connection_mid_x(Rc::new(slint::VecModel::from(c.connection_lines.mid_x)).into());
                    ui.set_cascade_connection_mid_y(Rc::new(slint::VecModel::from(c.connection_lines.mid_y)).into());
                    ui.set_cascade_connection_length(Rc::new(slint::VecModel::from(c.connection_lines.length)).into());
                    ui.set_cascade_connection_angle(Rc::new(slint::VecModel::from(c.connection_lines.angle_deg)).into());
                    ui.set_cascade_feedback_op(c.feedback_op as i32);
                }
                app::SlintExtra::Bloom(b) => {
                    ui.set_active_kind(29);
                    ui.set_bloom_running(b.running);
                    ui.set_bloom_shape_index(b.shape_index as i32);
                    ui.set_bloom_pattern_name(b.pattern_name.into());
                    let outer_x: Vec<f32> = b.outer.iter().map(|(x, _, _, _)| *x).collect();
                    let outer_y: Vec<f32> = b.outer.iter().map(|(_, y, _, _)| *y).collect();
                    let outer_active: Vec<bool> = b.outer.iter().map(|(_, _, a, _)| *a).collect();
                    let outer_lit: Vec<bool> = b.outer.iter().map(|(_, _, _, l)| *l).collect();
                    ui.set_bloom_outer_x(Rc::new(slint::VecModel::from(outer_x)).into());
                    ui.set_bloom_outer_y(Rc::new(slint::VecModel::from(outer_y)).into());
                    ui.set_bloom_outer_active(Rc::new(slint::VecModel::from(outer_active)).into());
                    ui.set_bloom_outer_lit(Rc::new(slint::VecModel::from(outer_lit.clone())).into());
                    let inner_x: Vec<f32> = b.inner.iter().map(|(x, _, _, _)| *x).collect();
                    let inner_y: Vec<f32> = b.inner.iter().map(|(_, y, _, _)| *y).collect();
                    let inner_lit: Vec<bool> = b.inner.iter().map(|(_, _, l, _)| *l).collect();
                    let inner_frac: Vec<f32> = b.inner.iter().map(|(_, _, _, f)| *f).collect();
                    ui.set_bloom_inner_x(Rc::new(slint::VecModel::from(inner_x)).into());
                    ui.set_bloom_inner_y(Rc::new(slint::VecModel::from(inner_y)).into());
                    ui.set_bloom_inner_lit(Rc::new(slint::VecModel::from(inner_lit)).into());
                    ui.set_bloom_inner_frac(Rc::new(slint::VecModel::from(inner_frac)).into());

                    // The connecting spiral -- Anemone's own dots are
                    // never a closed ring (each is on its own ring),
                    // so no closing segment, unlike the shared `Shape`
                    // arm below which also handles Madness's ring.
                    let mut line_mid_x = Vec::new();
                    let mut line_mid_y = Vec::new();
                    let mut line_len = Vec::new();
                    let mut line_angle = Vec::new();
                    for w in b.inner.windows(2) {
                        let (x0, y0) = (w[0].0, w[0].1);
                        let (x1, y1) = (w[1].0, w[1].1);
                        let dx = x1 - x0;
                        let dy = y1 - y0;
                        line_mid_x.push((x0 + x1) / 2.0);
                        line_mid_y.push((y0 + y1) / 2.0);
                        line_len.push((dx * dx + dy * dy).sqrt());
                        line_angle.push(dy.atan2(dx).to_degrees());
                    }
                    ui.set_bloom_line_mid_x(Rc::new(slint::VecModel::from(line_mid_x)).into());
                    ui.set_bloom_line_mid_y(Rc::new(slint::VecModel::from(line_mid_y)).into());
                    ui.set_bloom_line_length(Rc::new(slint::VecModel::from(line_len)).into());
                    ui.set_bloom_line_angle(Rc::new(slint::VecModel::from(line_angle)).into());

                    let outer_flash_angle: Vec<f32> = b.outer.iter().map(|(x, y, _, _)| y.atan2(*x).to_degrees()).collect();
                    ui.set_bloom_outer_flash_angle(Rc::new(slint::VecModel::from(outer_flash_angle)).into());
                    ui.set_bloom_outer_flash_active(Rc::new(slint::VecModel::from(outer_lit)).into());
                }
                app::SlintExtra::Shape(s) => {
                    ui.set_active_kind(5);
                    ui.set_shape_running(s.running);
                    ui.set_shape_closed(s.closed);
                    let outer_x: Vec<f32> = s.outer.iter().map(|(x, _, _, _)| *x).collect();
                    let outer_y: Vec<f32> = s.outer.iter().map(|(_, y, _, _)| *y).collect();
                    let outer_active: Vec<bool> = s.outer.iter().map(|(_, _, a, _)| *a).collect();
                    let outer_lit: Vec<bool> = s.outer.iter().map(|(_, _, _, l)| *l).collect();
                    ui.set_shape_outer_x(Rc::new(slint::VecModel::from(outer_x)).into());
                    ui.set_shape_outer_y(Rc::new(slint::VecModel::from(outer_y)).into());
                    ui.set_shape_outer_active(Rc::new(slint::VecModel::from(outer_active)).into());
                    ui.set_shape_outer_lit(Rc::new(slint::VecModel::from(outer_lit.clone())).into());
                    let inner_x: Vec<f32> = s.inner.iter().map(|(x, _, _)| *x).collect();
                    let inner_y: Vec<f32> = s.inner.iter().map(|(_, y, _)| *y).collect();
                    let inner_lit: Vec<bool> = s.inner.iter().map(|(_, _, l)| *l).collect();
                    ui.set_shape_inner_x(Rc::new(slint::VecModel::from(inner_x)).into());
                    ui.set_shape_inner_y(Rc::new(slint::VecModel::from(inner_y)).into());
                    ui.set_shape_inner_lit(Rc::new(slint::VecModel::from(inner_lit)).into());

                    // The connecting web -- consecutive inner dots,
                    // plus the closing segment for Madness's ring (see
                    // `s.closed`). Same "fraction of radius, angle in
                    // degrees" derivation every other rotated
                    // line-segment visual in this file uses, just
                    // computed from the already-normalized -1..1
                    // `s.inner` points instead of a fixed pixel panel.
                    let mut line_mid_x = Vec::new();
                    let mut line_mid_y = Vec::new();
                    let mut line_len = Vec::new();
                    let mut line_angle = Vec::new();
                    let mut push_segment = |(x0, y0): (f32, f32), (x1, y1): (f32, f32)| {
                        let dx = x1 - x0;
                        let dy = y1 - y0;
                        line_mid_x.push((x0 + x1) / 2.0);
                        line_mid_y.push((y0 + y1) / 2.0);
                        line_len.push((dx * dx + dy * dy).sqrt());
                        line_angle.push(dy.atan2(dx).to_degrees());
                    };
                    for w in s.inner.windows(2) {
                        push_segment((w[0].0, w[0].1), (w[1].0, w[1].1));
                    }
                    if s.closed && s.inner.len() >= 2 {
                        let last = s.inner[s.inner.len() - 1];
                        let first = s.inner[0];
                        push_segment((last.0, last.1), (first.0, first.1));
                    }
                    ui.set_shape_inner_line_mid_x(Rc::new(slint::VecModel::from(line_mid_x)).into());
                    ui.set_shape_inner_line_mid_y(Rc::new(slint::VecModel::from(line_mid_y)).into());
                    ui.set_shape_inner_line_length(Rc::new(slint::VecModel::from(line_len)).into());
                    ui.set_shape_inner_line_angle(Rc::new(slint::VecModel::from(line_angle)).into());

                    // One flash line per lit outer dot, center to that
                    // dot -- always length 1.0 (outer dots sit exactly
                    // on the boundary ring), just the angle varies.
                    let outer_flash_angle: Vec<f32> = s.outer.iter().map(|(x, y, _, _)| y.atan2(*x).to_degrees()).collect();
                    ui.set_shape_outer_flash_angle(Rc::new(slint::VecModel::from(outer_flash_angle)).into());
                    ui.set_shape_outer_flash_active(Rc::new(slint::VecModel::from(outer_lit)).into());
                }
                app::SlintExtra::Nebula(n) => {
                    ui.set_active_kind(6);
                    let well_x: Vec<f32> = n.wells.iter().map(|(x, _, _, _)| *x).collect();
                    let well_y: Vec<f32> = n.wells.iter().map(|(_, y, _, _)| *y).collect();
                    let well_active: Vec<bool> = n.wells.iter().map(|(_, _, a, _)| *a).collect();
                    let well_lit: Vec<bool> = n.wells.iter().map(|(_, _, _, l)| *l).collect();
                    ui.set_nebula_well_x(Rc::new(slint::VecModel::from(well_x)).into());
                    ui.set_nebula_well_y(Rc::new(slint::VecModel::from(well_y)).into());
                    ui.set_nebula_well_active(Rc::new(slint::VecModel::from(well_active)).into());
                    ui.set_nebula_well_lit(Rc::new(slint::VecModel::from(well_lit)).into());
                    let px: Vec<f32> = n.particles.iter().map(|(x, _, _)| *x).collect();
                    let py: Vec<f32> = n.particles.iter().map(|(_, y, _)| *y).collect();
                    let pb: Vec<f32> = n.particles.iter().map(|(_, _, b)| *b).collect();
                    ui.set_nebula_particle_x(Rc::new(slint::VecModel::from(px)).into());
                    ui.set_nebula_particle_y(Rc::new(slint::VecModel::from(py)).into());
                    ui.set_nebula_particle_brightness(Rc::new(slint::VecModel::from(pb)).into());
                }
                app::SlintExtra::Pams(p) => {
                    ui.set_active_kind(8);
                    ui.set_pams_channel_index(p.channel_index as i32);
                    ui.set_pams_history(Rc::new(slint::VecModel::from(p.history)).into());
                    ui.set_pams_value(p.value);
                }
                app::SlintExtra::Orbit(o) => {
                    ui.set_active_kind(9);
                    ui.set_orbit_x(o.x);
                    ui.set_orbit_y(o.y);
                    ui.set_orbit_value(o.value);
                }
                app::SlintExtra::Prism(p) => {
                    ui.set_active_kind(10);
                    let tx: Vec<f32> = p.ticks.iter().map(|(x, _)| *x).collect();
                    let th: Vec<f32> = p.ticks.iter().map(|(_, h)| *h).collect();
                    ui.set_prism_tick_x(Rc::new(slint::VecModel::from(tx)).into());
                    ui.set_prism_tick_height(Rc::new(slint::VecModel::from(th)).into());
                    ui.set_prism_caption(p.caption.into());
                }
                app::SlintExtra::Nautilus(n) => {
                    ui.set_active_kind(11);
                    ui.set_nautilus_delay_mode_name(n.delay_mode_name.into());
                    ui.set_nautilus_delay_mode_index(n.delay_mode_index as i32);
                    ui.set_nautilus_feedback_mode_name(n.feedback_mode_name.into());
                    ui.set_nautilus_feedback_mode_index(n.feedback_mode_index as i32);
                    ui.set_nautilus_chroma_name(n.chroma_name.into());
                    ui.set_nautilus_chroma_index(n.chroma_index as i32);
                    ui.set_nautilus_frozen(n.frozen);
                    ui.set_nautilus_feedback_amount(n.feedback_amount);
                    ui.set_nautilus_line_level(Rc::new(slint::VecModel::from(n.line_level.to_vec())).into());
                    ui.set_nautilus_line_pulse(Rc::new(slint::VecModel::from(n.line_pulse.to_vec())).into());
                    ui.set_nautilus_line_active(Rc::new(slint::VecModel::from(n.line_active.to_vec())).into());
                }
                app::SlintExtra::Sequencer(s) => {
                    ui.set_active_kind(12);
                    ui.set_sequencer_header(s.header.into());
                    let active: Vec<bool> = s.steps.iter().map(|(a, _, _, _, _)| *a).collect();
                    let trimmed: Vec<bool> = s.steps.iter().map(|(_, t, _, _, _)| *t).collect();
                    let playhead: Vec<bool> = s.steps.iter().map(|(_, _, p, _, _)| *p).collect();
                    let focused: Vec<bool> = s.steps.iter().map(|(_, _, _, f, _)| *f).collect();
                    let labels: Vec<slint::SharedString> = s.steps.iter().map(|(_, _, _, _, l)| l.as_str().into()).collect();
                    ui.set_sequencer_step_active(Rc::new(slint::VecModel::from(active)).into());
                    ui.set_sequencer_step_trimmed(Rc::new(slint::VecModel::from(trimmed)).into());
                    ui.set_sequencer_step_playhead(Rc::new(slint::VecModel::from(playhead)).into());
                    ui.set_sequencer_step_focused(Rc::new(slint::VecModel::from(focused)).into());
                    ui.set_sequencer_step_label(Rc::new(slint::VecModel::from(labels)).into());
                    ui.set_sequencer_current_pattern(s.current_pattern as i32);
                    ui.set_sequencer_num_patterns(s.num_patterns as i32);
                    ui.set_sequencer_song_mode(s.song_mode);
                    ui.set_sequencer_song_pos(s.song_pos as i32);
                    ui.set_sequencer_song_length(s.song_length as i32);
                    let song_pattern: Vec<i32> = s.song_slots.iter().map(|(p, _)| *p as i32).collect();
                    let song_repeats: Vec<i32> = s.song_slots.iter().map(|(_, r)| *r as i32).collect();
                    ui.set_sequencer_song_slot_pattern(Rc::new(slint::VecModel::from(song_pattern)).into());
                    ui.set_sequencer_song_slot_repeats(Rc::new(slint::VecModel::from(song_repeats)).into());
                    ui.set_sequencer_pad_perform(s.pad_perform);
                    ui.set_sequencer_last_touched_pad(s.last_touched_pad as i32);
                    ui.set_sequencer_pad_loaded(Rc::new(slint::VecModel::from(s.pad_loaded)).into());
                }
                app::SlintExtra::Clouds(c) => {
                    ui.set_active_kind(13);
                    ui.set_clouds_mode(c.playback_mode as i32);
                    ui.set_clouds_mode_name(c.playback_mode_name.into());
                    ui.set_clouds_frozen(c.frozen);
                    ui.set_clouds_waveform_mid_x(Rc::new(slint::VecModel::from(c.waveform.mid_x)).into());
                    ui.set_clouds_waveform_mid_y(Rc::new(slint::VecModel::from(c.waveform.mid_y)).into());
                    ui.set_clouds_waveform_length(Rc::new(slint::VecModel::from(c.waveform.length)).into());
                    ui.set_clouds_waveform_angle(Rc::new(slint::VecModel::from(c.waveform.angle_deg)).into());
                }
                app::SlintExtra::Beads(b) => {
                    ui.set_active_kind(14);
                    ui.set_beads_mode_name(b.mode_name.into());
                    ui.set_beads_frozen(b.frozen);
                    ui.set_beads_delay_mode(b.is_delay_mode);
                    ui.set_beads_waveform_mid_x(Rc::new(slint::VecModel::from(b.waveform.mid_x)).into());
                    ui.set_beads_waveform_mid_y(Rc::new(slint::VecModel::from(b.waveform.mid_y)).into());
                    ui.set_beads_waveform_length(Rc::new(slint::VecModel::from(b.waveform.length)).into());
                    ui.set_beads_waveform_angle(Rc::new(slint::VecModel::from(b.waveform.angle_deg)).into());
                    let grain_x: Vec<f32> = b.grain_dots.iter().map(|(x, _)| *x).collect();
                    let grain_brightness: Vec<f32> = b.grain_dots.iter().map(|(_, e)| *e).collect();
                    ui.set_beads_grain_x(Rc::new(slint::VecModel::from(grain_x)).into());
                    ui.set_beads_grain_brightness(Rc::new(slint::VecModel::from(grain_brightness)).into());
                }
                app::SlintExtra::BlackHole(h) => {
                    ui.set_active_kind(15);
                    ui.set_black_hole_algorithm_name(h.algorithm_name.into());
                    ui.set_black_hole_category_name(h.category_name.into());
                    ui.set_black_hole_category_index(h.category_index as i32);
                    ui.set_black_hole_clip(h.clip);
                    ui.set_black_hole_waveform_mid_x(Rc::new(slint::VecModel::from(h.waveform.mid_x)).into());
                    ui.set_black_hole_waveform_mid_y(Rc::new(slint::VecModel::from(h.waveform.mid_y)).into());
                    ui.set_black_hole_waveform_length(Rc::new(slint::VecModel::from(h.waveform.length)).into());
                    ui.set_black_hole_waveform_angle(Rc::new(slint::VecModel::from(h.waveform.angle_deg)).into());
                    let labels: Vec<slint::SharedString> = h.param_labels.iter().map(|s| s.as_str().into()).collect();
                    ui.set_black_hole_param_labels(Rc::new(slint::VecModel::from(labels)).into());
                    ui.set_black_hole_param_values(Rc::new(slint::VecModel::from(h.param_values.to_vec())).into());
                    ui.set_black_hole_param_bold(Rc::new(slint::VecModel::from(h.param_bold.to_vec())).into());
                }
                app::SlintExtra::QueenOfPentacles(q) => {
                    ui.set_active_kind(16);
                    ui.set_qop_map_name(q.map_name.into());
                    ui.set_qop_r(q.r);
                    ui.set_qop_frozen(q.frozen);
                    ui.set_qop_trajectory_mid_x(Rc::new(slint::VecModel::from(q.trajectory.mid_x)).into());
                    ui.set_qop_trajectory_mid_y(Rc::new(slint::VecModel::from(q.trajectory.mid_y)).into());
                    ui.set_qop_trajectory_length(Rc::new(slint::VecModel::from(q.trajectory.length)).into());
                    ui.set_qop_trajectory_angle(Rc::new(slint::VecModel::from(q.trajectory.angle_deg)).into());
                    ui.set_qop_cv(q.cv);
                    ui.set_qop_smooth_cv(q.smooth_cv);
                    ui.set_qop_gate(q.gate);
                    ui.set_qop_gate_mode_name(q.gate_mode_name.into());
                    ui.set_qop_delta(q.delta);
                    ui.set_qop_threshold(q.threshold);
                }
                app::SlintExtra::NaturalGate(n) => {
                    ui.set_active_kind(17);
                    ui.set_ng_ch1_trace_mid_x(Rc::new(slint::VecModel::from(n.ch1_trace.mid_x)).into());
                    ui.set_ng_ch1_trace_mid_y(Rc::new(slint::VecModel::from(n.ch1_trace.mid_y)).into());
                    ui.set_ng_ch1_trace_length(Rc::new(slint::VecModel::from(n.ch1_trace.length)).into());
                    ui.set_ng_ch1_trace_angle(Rc::new(slint::VecModel::from(n.ch1_trace.angle_deg)).into());
                    ui.set_ng_ch1_now(n.ch1_now);
                    ui.set_ng_ch1_open(n.ch1_open);
                    ui.set_ng_ch1_hit(n.ch1_hit);
                    ui.set_ng_ch2_trace_mid_x(Rc::new(slint::VecModel::from(n.ch2_trace.mid_x)).into());
                    ui.set_ng_ch2_trace_mid_y(Rc::new(slint::VecModel::from(n.ch2_trace.mid_y)).into());
                    ui.set_ng_ch2_trace_length(Rc::new(slint::VecModel::from(n.ch2_trace.length)).into());
                    ui.set_ng_ch2_trace_angle(Rc::new(slint::VecModel::from(n.ch2_trace.angle_deg)).into());
                    ui.set_ng_ch2_now(n.ch2_now);
                    ui.set_ng_ch2_open(n.ch2_open);
                    ui.set_ng_ch2_hit(n.ch2_hit);
                }
                app::SlintExtra::TuringMachine(t) => {
                    ui.set_active_kind(18);
                    ui.set_tm_bits(Rc::new(slint::VecModel::from(t.bits.to_vec())).into());
                    ui.set_tm_active_len(t.active_len as i32);
                    ui.set_tm_write_index(t.write_index as i32);
                    ui.set_tm_pulse(t.pulse);
                    ui.set_tm_cv(t.cv);
                    ui.set_tm_keep_probability(t.keep_probability);
                    ui.set_tm_inverted_feedback(t.inverted_feedback);
                    ui.set_tm_double_locked(t.double_locked);
                }
                app::SlintExtra::Rainmaker(r) => {
                    ui.set_active_kind(19);
                    ui.set_rm_groove_name(r.groove_name.into());
                    ui.set_rm_groove_amount(r.groove_amount);
                    ui.set_rm_grid_label(r.grid_label.into());
                    ui.set_rm_beats_spanned(r.beats_spanned.max(1.0));
                    let tap_time: Vec<f32> = r.taps.iter().map(|(t, _, _, _)| *t).collect();
                    let tap_level: Vec<f32> = r.taps.iter().map(|(_, l, _, _)| *l).collect();
                    let tap_pan: Vec<f32> = r.taps.iter().map(|(_, _, p, _)| *p).collect();
                    let tap_muted: Vec<bool> = r.taps.iter().map(|(_, _, _, m)| *m).collect();
                    ui.set_rm_tap_time(Rc::new(slint::VecModel::from(tap_time)).into());
                    ui.set_rm_tap_level(Rc::new(slint::VecModel::from(tap_level)).into());
                    ui.set_rm_tap_pan(Rc::new(slint::VecModel::from(tap_pan)).into());
                    ui.set_rm_tap_muted(Rc::new(slint::VecModel::from(tap_muted)).into());
                }
                app::SlintExtra::Starlab(s) => {
                    ui.set_active_kind(20);
                    ui.set_starlab_texture_name(s.texture_name.into());
                    ui.set_starlab_texture_index(s.texture_index as i32);
                    ui.set_starlab_infinite(s.infinite);
                    ui.set_starlab_karplus(s.karplus_mode);
                    ui.set_starlab_lfo_phase(s.lfo_phase);
                    ui.set_starlab_tank_energy(s.tank_energy);
                    ui.set_starlab_waveform_mid_x(Rc::new(slint::VecModel::from(s.waveform.mid_x)).into());
                    ui.set_starlab_waveform_mid_y(Rc::new(slint::VecModel::from(s.waveform.mid_y)).into());
                    ui.set_starlab_waveform_length(Rc::new(slint::VecModel::from(s.waveform.length)).into());
                    ui.set_starlab_waveform_angle(Rc::new(slint::VecModel::from(s.waveform.angle_deg)).into());
                }
                app::SlintExtra::Warps(w) => {
                    ui.set_active_kind(21);
                    let name = match w.next_algorithm_name {
                        Some(next) if w.crossfade_frac > 0.02 => format!("{} -> {} ({:.0}%)", w.algorithm_name, next, w.crossfade_frac * 100.0),
                        _ => w.algorithm_name,
                    };
                    ui.set_warps_algorithm_name(name.into());
                    ui.set_warps_is_vocoder(w.is_vocoder);
                    ui.set_warps_vocoder_frozen(w.vocoder_frozen);
                    ui.set_warps_osc_enabled(w.osc_enabled);
                    ui.set_warps_osc_waveform_name(w.osc_waveform_name.into());
                    ui.set_warps_carrier_mid_x(Rc::new(slint::VecModel::from(w.carrier_trace.mid_x)).into());
                    ui.set_warps_carrier_mid_y(Rc::new(slint::VecModel::from(w.carrier_trace.mid_y)).into());
                    ui.set_warps_carrier_length(Rc::new(slint::VecModel::from(w.carrier_trace.length)).into());
                    ui.set_warps_carrier_angle(Rc::new(slint::VecModel::from(w.carrier_trace.angle_deg)).into());
                    ui.set_warps_modulator_mid_x(Rc::new(slint::VecModel::from(w.modulator_trace.mid_x)).into());
                    ui.set_warps_modulator_mid_y(Rc::new(slint::VecModel::from(w.modulator_trace.mid_y)).into());
                    ui.set_warps_modulator_length(Rc::new(slint::VecModel::from(w.modulator_trace.length)).into());
                    ui.set_warps_modulator_angle(Rc::new(slint::VecModel::from(w.modulator_trace.angle_deg)).into());
                    ui.set_warps_output_mid_x(Rc::new(slint::VecModel::from(w.output_trace.mid_x)).into());
                    ui.set_warps_output_mid_y(Rc::new(slint::VecModel::from(w.output_trace.mid_y)).into());
                    ui.set_warps_output_length(Rc::new(slint::VecModel::from(w.output_trace.length)).into());
                    ui.set_warps_output_angle(Rc::new(slint::VecModel::from(w.output_trace.angle_deg)).into());
                    ui.set_warps_vocoder_bands(Rc::new(slint::VecModel::from(w.vocoder_band_levels.to_vec())).into());
                }
                app::SlintExtra::Mixer(m) => {
                    ui.set_active_kind(22);
                    ui.set_mixer_master(m.master);
                    ui.set_mixer_master_db(m.master_db.into());
                    let fader: Vec<f32> = m.channels.iter().map(|(_, f, _)| (*f / 1.5).clamp(0.0, 1.0)).collect();
                    let live: Vec<f32> = m.channels.iter().map(|(_, _, l)| l.clamp(0.0, 1.0)).collect();
                    let names: Vec<slint::SharedString> = m.channels.iter().map(|(n, _, _)| n.to_uppercase().into()).collect();
                    let dbs: Vec<slint::SharedString> = m.dbs.iter().map(|d| d.as_str().into()).collect();
                    if !model_matches(&ui.get_mixer_names(), &names) {
                        ui.set_mixer_names(Rc::new(slint::VecModel::from(names)).into());
                    }
                    ui.set_mixer_fader(Rc::new(slint::VecModel::from(fader)).into());
                    ui.set_mixer_live(Rc::new(slint::VecModel::from(live)).into());
                    ui.set_mixer_dbs(Rc::new(slint::VecModel::from(dbs)).into());
                    ui.set_mixer_muted(Rc::new(slint::VecModel::from(m.muted)).into());
                    ui.set_mixer_solo(Rc::new(slint::VecModel::from(m.solo)).into());
                    ui.set_mixer_armed(Rc::new(slint::VecModel::from(m.armed)).into());
                    ui.set_mixer_studio_recording(m.studio_recording);
                    ui.set_mixer_selected(m.selected);
                }
                app::SlintExtra::CvOut(c) => {
                    ui.set_active_kind(23);
                    ui.set_cv_out_midi_channel(c.midi_channel as i32);
                    ui.set_cv_out_levels(Rc::new(slint::VecModel::from(c.levels.to_vec())).into());
                }
                app::SlintExtra::Magnito(m) => {
                    ui.set_active_kind(24);
                    ui.set_magnito_loop_mid_x(Rc::new(slint::VecModel::from(m.loop_trace.mid_x)).into());
                    ui.set_magnito_loop_mid_y(Rc::new(slint::VecModel::from(m.loop_trace.mid_y)).into());
                    ui.set_magnito_loop_length(Rc::new(slint::VecModel::from(m.loop_trace.length)).into());
                    ui.set_magnito_loop_angle(Rc::new(slint::VecModel::from(m.loop_trace.angle_deg)).into());
                    ui.set_magnito_bias(m.bias);
                    ui.set_magnito_unlimited(m.unlimited);
                    ui.set_magnito_wobble_mid_x(Rc::new(slint::VecModel::from(m.wobble_trace.mid_x)).into());
                    ui.set_magnito_wobble_mid_y(Rc::new(slint::VecModel::from(m.wobble_trace.mid_y)).into());
                    ui.set_magnito_wobble_length(Rc::new(slint::VecModel::from(m.wobble_trace.length)).into());
                    ui.set_magnito_wobble_angle(Rc::new(slint::VecModel::from(m.wobble_trace.angle_deg)).into());
                    ui.set_magnito_wow_flutter_depth(m.wow_flutter_depth);
                    ui.set_magnito_hiss_level(m.hiss_level);
                    ui.set_magnito_wear(m.wear);
                    ui.set_magnito_dropout(m.dropout_active);
                    ui.set_magnito_output_peak(m.output_peak);
                }
                app::SlintExtra::Theme(t) => {
                    ui.set_active_kind(25);
                    ui.set_settings_section(t.section as i32);ui.set_settings_detail(t.detail.into());ui.set_settings_value(t.value.into());ui.set_settings_help(t.help.into());
                    ui.set_settings_output(t.output.into());ui.set_settings_input(t.input.into());ui.set_settings_count(t.device_count as i32);
                    ui.set_theme_editing_bg(t.editing_background);
                    ui.set_theme_hex(if t.editing_background {
                        format!("#{:02X}{:02X}{:02X}", t.background_rgb.0, t.background_rgb.1, t.background_rgb.2)
                    } else {
                        format!("#{:02X}{:02X}{:02X}", t.accent_rgb.0, t.accent_rgb.1, t.accent_rgb.2)
                    }.into());
                    ui.set_theme_marker_x(t.marker_x);
                    ui.set_theme_marker_y(t.marker_y);
                }
                app::SlintExtra::Tonestack(t) => {
                    ui.set_active_kind(26);
                    ui.set_tonestack_voicing_name(t.voicing_name.into());
                    let (mid_x, mid_y, length, angle_deg) = app::polyline_segments(&t.waveform, 260.0, 90.0, true);
                    ui.set_tonestack_waveform_mid_x(Rc::new(slint::VecModel::from(mid_x)).into());
                    ui.set_tonestack_waveform_mid_y(Rc::new(slint::VecModel::from(mid_y)).into());
                    ui.set_tonestack_waveform_length(Rc::new(slint::VecModel::from(length)).into());
                    ui.set_tonestack_waveform_angle(Rc::new(slint::VecModel::from(angle_deg)).into());
                    ui.set_tonestack_output_peak(t.output_peak);
                    ui.set_tonestack_gate_closed(t.gate_closed);
                }
                app::SlintExtra::SampleDrum(s) => {
                    ui.set_active_kind(27);
                    ui.set_sample_drum_channel(s.channel as i32);
                    ui.set_sample_drum_sample_name(s.sample_name.into());
                    ui.set_sample_drum_num_slices(s.num_slices as i32);
                    ui.set_sample_drum_step_index(s.step_index as i32);
                    let (mid_x, mid_y, length, angle_deg) = app::polyline_segments(&s.waveform, 260.0, 110.0, true);
                    ui.set_sample_drum_waveform_mid_x(Rc::new(slint::VecModel::from(mid_x)).into());
                    ui.set_sample_drum_waveform_mid_y(Rc::new(slint::VecModel::from(mid_y)).into());
                    ui.set_sample_drum_waveform_length(Rc::new(slint::VecModel::from(length)).into());
                    ui.set_sample_drum_waveform_angle(Rc::new(slint::VecModel::from(angle_deg)).into());
                    ui.set_sample_drum_source_waveform(Rc::new(slint::VecModel::from(s.source_waveform)).into());
                    let (lowers, uppers): (Vec<f32>, Vec<f32>) = s.slice_bounds.into_iter().unzip();
                    ui.set_sample_drum_slice_lowers(Rc::new(slint::VecModel::from(lowers)).into());
                    ui.set_sample_drum_slice_uppers(Rc::new(slint::VecModel::from(uppers)).into());
                }
                app::SlintExtra::Visualizer(v) => {
                    ui.set_active_kind(28);
                    ui.set_visualizer_mode_kind(v.mode_kind as i32);
                    ui.set_visualizer_mode_name(v.mode_name.into());
                    ui.set_visualizer_spectrum(Rc::new(slint::VecModel::from(v.spectrum)).into());
                    ui.set_visualizer_waveform_mid_x(Rc::new(slint::VecModel::from(v.waveform.mid_x)).into());
                    ui.set_visualizer_waveform_mid_y(Rc::new(slint::VecModel::from(v.waveform.mid_y)).into());
                    ui.set_visualizer_waveform_length(Rc::new(slint::VecModel::from(v.waveform.length)).into());
                    ui.set_visualizer_waveform_angle(Rc::new(slint::VecModel::from(v.waveform.angle_deg)).into());
                    ui.set_visualizer_peak_level(v.peak_level);
                    ui.set_visualizer_rms_level(v.rms_level);
                    ui.set_visualizer_pitch_name(v.pitch_name.into());
                    ui.set_visualizer_scene_kind(v.scene_kind as i32);
                    ui.set_visualizer_scene_name(v.scene_name.into());
                    ui.set_visualizer_bass_level(v.bass_level);
                    ui.set_visualizer_treble_level(v.treble_level);
                    ui.set_visualizer_beat_pulse(v.beat_pulse);
                    ui.set_visualizer_car_x(v.car_x);
                    ui.set_visualizer_cat_paw_left(v.cat_paw_left);
                    ui.set_visualizer_monitor_on(v.monitor_on);
                }
                app::SlintExtra::Collection(c) => {
                    ui.set_collection_visual_lines(Rc::new(slint::VecModel::from(c.visual_lines)).into());
                    ui.set_collection_terrain(Rc::new(slint::VecModel::from(c.terrain)).into());
                    ui.set_active_kind(31); ui.set_collection_kind(c.kind);
                    ui.set_collection_controls(Rc::new(slint::VecModel::from(c.controls)).into());
                    ui.set_collection_buffer(Rc::new(slint::VecModel::from(c.buffer)).into());
                    ui.set_collection_tracks(Rc::new(slint::VecModel::from(c.tracks)).into());
                    ui.set_collection_voice_phases(Rc::new(slint::VecModel::from(c.voice_phases)).into());
                    ui.set_collection_notes(Rc::new(slint::VecModel::from(c.notes)).into());
                    ui.set_collection_genes(Rc::new(slint::VecModel::from(c.genes)).into());
                    let library_files:Vec<slint::SharedString>=c.library_files.into_iter().map(slint::SharedString::from).collect();if !model_matches(&ui.get_collection_library_files(),&library_files){ui.set_collection_library_files(Rc::new(slint::VecModel::from(library_files)).into());}
                    if !model_matches(&ui.get_collection_library_ids(),&c.library_ids){ui.set_collection_library_ids(Rc::new(slint::VecModel::from(c.library_ids)).into());}ui.set_collection_library_selected(c.library_selected);ui.set_collection_has_library(c.has_library);ui.set_collection_library_previewing(c.library_previewing);
                    ui.set_collection_files(Rc::new(slint::VecModel::from(c.files.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_collection_source_names(Rc::new(slint::VecModel::from(c.source_names.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_collection_reference(c.reference.into());
                    ui.set_collection_instrument(c.instrument.into());
                    ui.set_collection_frozen(c.frozen);
                    ui.set_collection_alternate(c.alternate);

                    ui.set_collection_status(c.status.into()); ui.set_collection_source(c.source.into()); ui.set_collection_hint(c.hint.into());
                    ui.set_collection_wave(Rc::new(slint::VecModel::from(c.wave)).into());
                    ui.set_collection_spectrum(Rc::new(slint::VecModel::from(c.spectrum)).into());
                    ui.set_collection_levels(Rc::new(slint::VecModel::from(c.levels)).into());
                    ui.set_collection_pads(Rc::new(slint::VecModel::from(c.pads)).into());
                    ui.set_collection_peak(c.peak); ui.set_collection_rms(c.rms);
                    ui.set_collection_phase(c.phase); ui.set_collection_duration(c.duration);
                    ui.set_collection_step(c.step); ui.set_collection_recording(c.recording); ui.set_collection_playing(c.playing);
                }
                app::SlintExtra::Forge(f) => {
                    ui.set_active_kind(34);
                    ui.set_forge_wave(Rc::new(slint::VecModel::from(f.wave)).into());ui.set_forge_starts(Rc::new(slint::VecModel::from(f.starts)).into());ui.set_forge_ends(Rc::new(slint::VecModel::from(f.ends)).into());ui.set_forge_levels(Rc::new(slint::VecModel::from(f.levels)).into());ui.set_forge_labels(Rc::new(slint::VecModel::from(f.labels.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_forge_name(f.name.into());ui.set_forge_status(f.status.into());ui.set_forge_mode(f.mode.into());ui.set_forge_source(f.source.into());ui.set_forge_chunk(f.selected);ui.set_forge_busy(f.busy);ui.set_forge_recording(f.recording);ui.set_forge_duration(f.duration);
                }
                app::SlintExtra::VectorFilter(f) => {
                    ui.set_active_kind(33);ui.set_filter_xyz(Rc::new(slint::VecModel::from(f.xyz)).into());ui.set_filter_wave(Rc::new(slint::VecModel::from(f.wave)).into());ui.set_filter_source(f.source.into());ui.set_filter_mode(f.mode.into());ui.set_filter_enabled(f.enabled);
                }
                app::SlintExtra::Portal(p) => {
                    ui.set_active_kind(32);
                    ui.set_portal_sources(Rc::new(slint::VecModel::from(p.sources.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_portal_targets(Rc::new(slint::VecModel::from(p.targets.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_portal_amounts(Rc::new(slint::VecModel::from(p.amounts)).into());ui.set_portal_levels(Rc::new(slint::VecModel::from(p.levels)).into());ui.set_portal_enabled(Rc::new(slint::VecModel::from(p.enabled)).into());
                    ui.set_portal_cable(p.selected);ui.set_portal_active(p.active);ui.set_portal_status(p.status.into());
                }
                app::SlintExtra::Atlas(a) => {
                    ui.set_active_kind(42);
                    ui.set_atlas_name(a.name.into());
                    ui.set_atlas_category(a.category.into());
                    ui.set_atlas_description(a.description.into());
                    ui.set_atlas_index(a.index.into());
                    ui.set_atlas_macro_names(Rc::new(slint::VecModel::from(a.macro_names.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_atlas_macro_values(Rc::new(slint::VecModel::from(a.macro_values)).into());
                    ui.set_atlas_macro_used(Rc::new(slint::VecModel::from(a.macro_used)).into());
                    ui.set_atlas_morph(a.morph);
                    ui.set_atlas_states(a.states as i32);
                    ui.set_atlas_morph_label(a.morph_label.into());
                    ui.set_atlas_spectrum_view(a.spectrum_view);
                    ui.set_atlas_spectrum(Rc::new(slint::VecModel::from(a.spectrum)).into());
                    let (mid_x, mid_y, length, angle_deg) = app::polyline_segments(&a.scope, 290.0, 40.0, true);
                    ui.set_atlas_scope_mid_x(Rc::new(slint::VecModel::from(mid_x)).into());
                    ui.set_atlas_scope_mid_y(Rc::new(slint::VecModel::from(mid_y)).into());
                    ui.set_atlas_scope_length(Rc::new(slint::VecModel::from(length)).into());
                    ui.set_atlas_scope_angle(Rc::new(slint::VecModel::from(angle_deg)).into());
                    ui.set_atlas_voices(a.voices.into());
                    ui.set_atlas_load(a.load);
                    ui.set_atlas_depth(a.depth.into());
                    ui.set_atlas_status(a.status.into());
                }
                app::SlintExtra::Grid(g) => {
                    ui.set_active_kind(41);
                    ui.set_grid_caption(g.caption.into());
                    ui.set_grid_title(g.title.into());
                    let cols = g.col_x.len().max(1);
                    ui.set_grid_cols(cols as i32);
                    ui.set_grid_rows(g.cells.len().div_ceil(cols) as i32);
                    ui.set_grid_col_x(Rc::new(slint::VecModel::from(g.col_x)).into());
                    ui.set_grid_cells(Rc::new(slint::VecModel::from(g.cells.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_grid_highlight(g.highlight);
                    ui.set_grid_footer(g.footer.into());
                    ui.set_grid_meter(g.meter);
                }
                app::SlintExtra::Norns(n) => {
                    ui.set_active_kind(40);
                    ui.set_norns_title(n.title.into());
                    ui.set_norns_mode(n.mode.into());
                    ui.set_norns_status(n.status.into());
                    ui.set_norns_peak(n.peak);
                    if let Some(image) = rgba_frame_to_slint_image(&n.frame_rgba, 128, 64) {
                        ui.set_norns_frame(image);
                    }
                }
                app::SlintExtra::Retro(r) => {
                    ui.set_active_kind(30);
                    ui.set_retro_console_name(r.console_name.into());
                    ui.set_retro_consoles(Rc::new(slint::VecModel::from(r.consoles.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_retro_loaded_name(r.loaded_name.into());ui.set_retro_rom_count(r.rom_count);ui.set_retro_has_frame(!r.frame_rgba.is_empty());
                    ui.set_retro_rom_name(r.rom_name.into());
                    ui.set_retro_running(r.running);
                    ui.set_retro_menu_visible(r.menu_visible);
                    ui.set_retro_status(r.status.into());
                    if let Some(image) = rgba_frame_to_slint_image(&r.frame_rgba, r.frame_w, r.frame_h) {
                        ui.set_retro_frame(image);
                    }
                }
                app::SlintExtra::Oracle(o) => {
                    ui.set_active_kind(35);
                    ui.set_oracle_patch_name(o.patch_name.into());
                    ui.set_oracle_kind_label(o.kind_label.into());
                    ui.set_oracle_mode(o.mode as i32);
                    ui.set_oracle_node_h(o.nodes.first().map_or(12.0, |n| n.h));
                    ui.set_oracle_node_x(Rc::new(slint::VecModel::from(o.nodes.iter().map(|n| n.x).collect::<Vec<_>>())).into());
                    ui.set_oracle_node_y(Rc::new(slint::VecModel::from(o.nodes.iter().map(|n| n.y).collect::<Vec<_>>())).into());
                    ui.set_oracle_node_w(Rc::new(slint::VecModel::from(o.nodes.iter().map(|n| n.w).collect::<Vec<_>>())).into());
                    ui.set_oracle_node_activity(Rc::new(slint::VecModel::from(o.nodes.iter().map(|n| n.activity).collect::<Vec<_>>())).into());
                    ui.set_oracle_node_voice(Rc::new(slint::VecModel::from(o.nodes.iter().map(|n| n.voice).collect::<Vec<_>>())).into());
                    ui.set_oracle_node_label(Rc::new(slint::VecModel::from(o.nodes.iter().map(|n| slint::SharedString::from(n.label.as_str())).collect::<Vec<_>>())).into());
                    ui.set_oracle_edge_mid_x(Rc::new(slint::VecModel::from(o.edges.mid_x)).into());
                    ui.set_oracle_edge_mid_y(Rc::new(slint::VecModel::from(o.edges.mid_y)).into());
                    ui.set_oracle_edge_length(Rc::new(slint::VecModel::from(o.edges.length)).into());
                    ui.set_oracle_edge_angle(Rc::new(slint::VecModel::from(o.edges.angle_deg)).into());
                    ui.set_oracle_forward_edges(o.forward_edges as i32);
                    let (mid_x, mid_y, length, angle_deg) = app::polyline_segments(&o.scope, 290.0, 28.0, true);
                    ui.set_oracle_scope_mid_x(Rc::new(slint::VecModel::from(mid_x)).into());
                    ui.set_oracle_scope_mid_y(Rc::new(slint::VecModel::from(mid_y)).into());
                    ui.set_oracle_scope_length(Rc::new(slint::VecModel::from(length)).into());
                    ui.set_oracle_scope_angle(Rc::new(slint::VecModel::from(angle_deg)).into());
                    ui.set_oracle_snaps(Rc::new(slint::VecModel::from(o.snaps.iter().map(|s| *s as i32).collect::<Vec<_>>())).into());
                    ui.set_oracle_morph_on(o.morph.is_some());
                    ui.set_oracle_morph(o.morph.unwrap_or(0.0));
                    ui.set_oracle_info(o.info.into());
                    ui.set_oracle_status(o.status.into());
                    ui.set_oracle_unstable(o.unstable);
                    ui.set_oracle_explain(o.explain.into());
                    ui.set_oracle_thinking(o.thinking.into());
                    ui.set_oracle_mic_level(o.mic_level);
                }
                app::SlintExtra::Pulsar(p) => {
                    ui.set_active_kind(36);
                    ui.set_pulsar_genre(p.genre_name.into());
                    ui.set_pulsar_bpm(p.bpm);
                    ui.set_pulsar_slot(p.slot as i32);
                    ui.set_pulsar_playing_slot(p.playing_slot.map_or(-1, |s| s as i32));
                    ui.set_pulsar_slot_filled(Rc::new(slint::VecModel::from(p.slot_filled.to_vec())).into());
                    ui.set_pulsar_in_fill(p.in_fill);
                    ui.set_pulsar_bar(p.bar as i32);
                    ui.set_pulsar_bars(p.bars as i32);
                    ui.set_pulsar_pad_mode(p.pad_mode.into());
                    ui.set_pulsar_record(p.record);
                    ui.set_pulsar_lane_names(Rc::new(slint::VecModel::from(p.lane_names.iter().map(|n| slint::SharedString::from(*n)).collect::<Vec<_>>())).into());
                    ui.set_pulsar_lane(p.lane as i32);
                    ui.set_pulsar_lane_locked(Rc::new(slint::VecModel::from(p.lane_locked.to_vec())).into());
                    ui.set_pulsar_lane_muted(Rc::new(slint::VecModel::from(p.lane_muted.to_vec())).into());
                    ui.set_pulsar_lane_flash(Rc::new(slint::VecModel::from(p.lane_flash.to_vec())).into());
                    ui.set_pulsar_cell_vel(Rc::new(slint::VecModel::from(p.cell_vel)).into());
                    ui.set_pulsar_cell_mark(Rc::new(slint::VecModel::from(p.cell_mark)).into());
                    ui.set_pulsar_playhead(p.playhead.map_or(-1, |c| c as i32));
                    let (cl, cc) = p.cursor.map_or((-1, -1), |(l, c)| (l as i32, c as i32));
                    ui.set_pulsar_cursor_lane(cl);
                    ui.set_pulsar_cursor_col(cc);
                    ui.set_pulsar_swing(p.swing_pct);
                    ui.set_pulsar_peak(p.peak);
                    ui.set_pulsar_status(p.status.into());
                }
                app::SlintExtra::Controller(c) => {
                    ui.set_active_kind(39);
                    ui.set_ctl_name(c.name.into());
                    ui.set_ctl_connected(c.connected);
                    ui.set_ctl_map(c.map.to_uppercase().into());
                    ui.set_ctl_learning(c.learning.into());
                    ui.set_ctl_buttons(Rc::new(slint::VecModel::from(c.buttons)).into());
                    ui.set_ctl_axes(Rc::new(slint::VecModel::from(c.axes)).into());
                    ui.set_ctl_status(c.status.into());
                }
                app::SlintExtra::Tinkertone(t) => {
                    ui.set_active_kind(37);
                    ui.set_tt_keys_held(Rc::new(slint::VecModel::from(t.keys_held)).into());
                    ui.set_tt_window(t.window as i32);
                    ui.set_tt_bass_layer(t.bass_layer);
                    ui.set_tt_bass_held(t.bass_held);
                    ui.set_tt_bass_sounding(t.bass_sounding);
                    ui.set_tt_preset(t.preset as i32);
                    ui.set_tt_preset_tones(Rc::new(slint::VecModel::from(t.preset_tones.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_tt_vibrato(t.vibrato);
                    ui.set_tt_sustain(t.sustain);
                    ui.set_tt_rhythm(apps::tinkertone::RHYTHM_NAMES[t.rhythm.min(5)].into());
                    ui.set_tt_tempo(t.tempo);
                    ui.set_tt_playing(t.playing);
                    ui.set_tt_synchro(t.synchro);
                    ui.set_tt_fill(t.fill);
                    ui.set_tt_bass_mode(t.bass_mode.into());
                    ui.set_tt_line_rec(t.line_rec);
                    ui.set_tt_line(Rc::new(slint::VecModel::from(t.line)).into());
                    ui.set_tt_line_pos(t.line_pos);
                    ui.set_tt_chord(t.chord.into());
                    ui.set_tt_step(t.step as i32);
                    ui.set_tt_steps(t.steps as i32);
                    ui.set_tt_steps_per_beat(t.steps_per_beat as i32);
                    ui.set_tt_bar(t.bar as i32);
                    ui.set_tt_drum_flash(Rc::new(slint::VecModel::from(t.drum_flash)).into());
                    ui.set_tt_volume(t.volume);
                    ui.set_tt_accomp(t.accomp);
                    ui.set_tt_peak(t.peak);
                }
                app::SlintExtra::Rev2(r) => {
                    ui.set_active_kind(44);
                    ui.set_r2_program(r.name.into()); ui.set_r2_source(r.source.into()); ui.set_r2_status(r.status.into());
                    ui.set_r2_section(r.section as i32); ui.set_r2_layer(r.layer as i32); ui.set_r2_page(r.page as i32);
                    ui.set_r2_sequence_page(r.sequence_page as i32); ui.set_r2_velocity_track(r.velocity_track as i32);
                    ui.set_r2_pages(r.pages as i32); ui.set_r2_selected(r.selected as i32);
                    ui.set_r2_dirty(r.dirty); ui.set_r2_comparing(r.comparing); ui.set_r2_peak(r.peak);
                    ui.set_r2_sections(Rc::new(slint::VecModel::from(r.sections.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_r2_labels(Rc::new(slint::VecModel::from(r.labels.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_r2_values(Rc::new(slint::VecModel::from(r.values.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
                    ui.set_r2_norms(Rc::new(slint::VecModel::from(r.norms)).into());
                    ui.set_r2_keys(Rc::new(slint::VecModel::from(r.keys)).into());
                }
                app::SlintExtra::Chop(ch) => {
                    ui.set_active_kind(45);
                    ui.set_ch_ending(ch.ending);ui.set_ch_queued_pad(ch.queued_pad);ui.set_ch_sync(ch.sync);ui.set_ch_fit_samples(ch.fit_samples);ui.set_ch_grid(ch.grid);ui.set_ch_sample_beats(ch.sample_beats);ui.set_ch_backing_beats(ch.backing_beats);ui.set_ch_beat_position(ch.beat_position);
                    let library_files:Vec<slint::SharedString>=ch.library_files.into_iter().map(slint::SharedString::from).collect();if !model_matches(&ui.get_ch_library_files(),&library_files){ui.set_ch_library_files(Rc::new(slint::VecModel::from(library_files)).into());}
                    if !model_matches(&ui.get_ch_library_ids(),&ch.library_ids){ui.set_ch_library_ids(Rc::new(slint::VecModel::from(ch.library_ids)).into());}ui.set_ch_library_selected(ch.library_selected);ui.set_ch_erase(ch.erase.into());ui.set_ch_loaded_backing(ch.loaded_backing);ui.set_ch_backing_name(ch.backing_name.into());
                    ui.set_ch_view(ch.view as i32);ui.set_ch_pad(ch.pad as i32);ui.set_ch_bank(ch.bank as i32);ui.set_ch_banks(ch.banks as i32);ui.set_ch_count(ch.count as i32);
                    ui.set_ch_filename(ch.filename.into());ui.set_ch_status(ch.status.into());
                    let strings=|v:Vec<String>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
                    ui.set_ch_names(strings(ch.names));ui.set_ch_loaded(Rc::new(slint::VecModel::from(ch.loaded)).into());
                    ui.set_ch_heads(Rc::new(slint::VecModel::from(ch.heads)).into());ui.set_ch_wave(Rc::new(slint::VecModel::from(ch.wave)).into());ui.set_ch_markers(Rc::new(slint::VecModel::from(ch.markers)).into());
                    ui.set_ch_zoom_wave(Rc::new(slint::VecModel::from(ch.zoom_wave)).into());ui.set_ch_wave_zoom(ch.wave_zoom);ui.set_ch_wave_start(ch.wave_start);ui.set_ch_source_seconds(ch.source_seconds);
                    ui.set_ch_seconds(ch.seconds);ui.set_ch_previewing(ch.previewing);ui.set_ch_preview_head(ch.preview_head);
                    ui.set_ch_beat(ch.beat);ui.set_ch_bpm(ch.bpm);ui.set_ch_beat_pattern(ch.beat_pattern.into());
                    ui.set_ch_armed(ch.armed);ui.set_ch_recording(ch.recording);ui.set_ch_looping(ch.looping);ui.set_ch_loop_head(ch.loop_head);
                    let rows:Vec<slint::SharedString>=ch.rows.into_iter().map(slint::SharedString::from).collect();
                    if !model_matches(&ui.get_ch_rows(),&rows){ui.set_ch_rows(Rc::new(slint::VecModel::from(rows)).into());}
                    ui.set_ch_values(strings(ch.values));ui.set_ch_selected(ch.selected as i32);
                }
                app::SlintExtra::None => ui.set_active_kind(0),
                app::SlintExtra::Rove(r) => {
                    ui.set_active_kind(47);
                    let (stroke, fill, accent, dim) = rove_graph(&r);
                    let strings=|v:Vec<String>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
                    ui.set_rove_kicker(r.kicker.into());
                    ui.set_rove_title(r.title.into());
                    ui.set_rove_layer(r.layer.into());
                    ui.set_rove_trace_path(stroke.into());
                    ui.set_rove_accent_path(accent.into());
                    ui.set_rove_dim_path(dim.into());
                    ui.set_rove_fill_alpha(if r.graph == 9 { 0.16 } else { 0.85 });
                    ui.set_rove_picture_height(if r.picture_height == 0 { 160 } else { r.picture_height as i32 });
                    ui.set_rove_tall(r.tall);
                    ui.set_rove_picture_width(if r.picture_width == 0 { 760 } else { r.picture_width as i32 });
                    ui.set_rove_split(r.split);
                    ui.set_rove_action(r.action.into());
                    ui.set_rove_surface(r.surface);
                    match &r.screen {
                        Some((rgba, w, h)) if *w > 0 && *h > 0 && rgba.len() >= (*w * *h * 4) as usize => {
                            let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(*w, *h);
                            buf.make_mut_bytes().copy_from_slice(&rgba[..(*w * *h * 4) as usize]);
                            ui.set_rove_screen(slint::Image::from_rgba8(buf));
                            ui.set_rove_screen_shown(true);
                        }
                        _ => ui.set_rove_screen_shown(false),
                    }
                    ui.set_rove_fill_path(fill.into());
                    ui.set_rove_leds(Rc::new(slint::VecModel::from(r.leds.iter().map(|c| slint::Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, *c as u8)).collect::<Vec<_>>())).into());
                    ui.set_rove_led_active(r.led_active);
                    ui.set_rove_tag_left(r.tag_left.into());
                    ui.set_rove_tag_right(r.tag_right.into());
                    // Same model while the labels are the same: a drag on a dial survives the frame.
                    let labels: Vec<slint::SharedString> = r.dials.iter().map(|d| d.label.to_uppercase().into()).collect();
                    if !model_matches(&ui.get_rove_dial_labels(), &labels) {
                        ui.set_rove_dial_labels(Rc::new(slint::VecModel::from(labels)).into());
                    }
                    let (dial_values, dial_subs): (Vec<String>, Vec<String>) = r.dials.iter().map(|d| split_unit(&d.value)).unzip();
                    ui.set_rove_dial_values(strings(dial_values));
                    ui.set_rove_dial_subs(strings(dial_subs));
                    ui.set_rove_dial_norms(Rc::new(slint::VecModel::from(r.dials.iter().map(|d| d.norm).collect::<Vec<_>>())).into());
                    ui.set_rove_dial_focus(Rc::new(slint::VecModel::from(r.dials.iter().map(|d| d.knob as i32).collect::<Vec<_>>())).into());
                    ui.set_rove_footer(r.footer.into());
                    ui.set_rove_level(r.level);
                    ui.set_rove_level_text(r.level_text.into());
                }
                app::SlintExtra::Screen(sc) => {
                    ui.set_active_kind(43);
                    ui.set_frame_width(sc.width as f32); ui.set_frame_height(sc.height as f32);
                    if let Some(image) = rgba_frame_to_slint_image(&sc.frame_rgba, sc.width, sc.height) {
                        ui.set_screen_frame(image);
                    }
                }
            }
}

#[path = "slint_common/instrument_preview.rs"]
mod instrument_preview;
#[path = "slint_common/showcase.rs"]
mod showcase;
#[path = "slint_common/display_preview.rs"]
mod display_preview;
#[path = "slint_common/key_target_preview.rs"]
mod key_target_preview;
#[path = "slint_common/bebot_preview.rs"]
mod bebot_preview;
#[path = "slint_common/chop_preview.rs"]
mod chop_preview;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--render-chop") {
        chop_preview::render(args.get(2).expect("usage: --render-chop OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-display") {
        display_preview::render(args.get(2).expect("usage: --render-display OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-key-target") {
        key_target_preview::render(args.get(2).expect("usage: --render-key-target OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-bebot") {
        bebot_preview::render(args.get(2).expect("usage: --render-bebot OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-atlas-howto") {
        instrument_preview::atlas_howto::render(args.get(2).expect("usage: --render-atlas-howto OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-stills") {
        showcase::stills(args.get(2).expect("usage: --render-stills OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-showcase") {
        showcase::render(args.get(2).expect("usage: --render-showcase OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-instruments") {
        instrument_preview::render(args.get(2).expect("usage: --render-instruments OUTPUT_DIRECTORY"));
        return;
    }
    // --- Real engine, real buses, real registry wiring -- exactly
    // main.rs's own setup, just without the embedded_graphics window
    // loop (Slint owns the window here instead). ---
    let cutoff = Arc::new(AtomicF32::new(1000.0));
    let sensitivity = Arc::new(AtomicF32::new(0.1));
    let nav_speed = Arc::new(AtomicF32::new(3.0));
    let show_cpu = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let midi_map = Arc::new(midi_map::MidiMap::new());
    let accent = Arc::new(theme::ThemeColor::new(theme::ACCENT_DEFAULT_HUE, theme::ACCENT_DEFAULT_SAT, theme::ACCENT_DEFAULT_VAL));
    let background = Arc::new(theme::ThemeColor::new(theme::BG_DEFAULT_HUE, theme::BG_DEFAULT_SAT, theme::BG_DEFAULT_VAL));
    let master_volume = Arc::new(AtomicF32::new(1.0));
    let modbus = Arc::new(ModBus::new());
    let audio_bus = Arc::new(AudioBus::new());
    let mixer_bus = Arc::new(MixerBus::new());
    let prism_cc = Arc::new(apps::prism::PrismCcTargets::new());

    let engine = audio::new_engine(Arc::clone(&master_volume));
    let (mut audio_host, device_state) = AudioHost::open_resilient(Arc::clone(&engine));
    println!("Live Home prototype -- output device: {}", device_state.current_output());
    let device_state = Arc::new(device_state);


    let sd_apps = manifest::sd_apps_dir();
    let manifests = manifest::discover_all(&[std::path::Path::new(APPS_DIR), sd_apps.as_path()]);
    println!("Found {} app manifest(s) in {APPS_DIR}", manifests.len());
    let note_bus = Arc::new(note_bus::NoteBus::new());
    // MIDI output ports become instruments any app can play.
    midi_devices::spawn(Arc::clone(&note_bus));
    // The I/O cards in the slots: read their EEPROMs and put their
    // inputs and outputs on the buses (see io_cards.rs). The first audio
    // card's input carries the computer's audio input in the sim.
    let io_cards = Arc::new(io_cards::IoCards::boot(&audio_bus, &modbus, Some(&note_bus)));
    audio_host.attach_input(io_cards.host_input.clone().unwrap_or_else(|| audio_bus.register("Hardware input")));
    let mut context = registry::standard_context(
        Arc::clone(&cutoff),
        Arc::clone(&device_state),
        Arc::clone(&sensitivity),
        Arc::clone(&nav_speed),
        Arc::clone(&modbus),
        Arc::clone(&audio_bus),
        Arc::clone(&master_volume),
        Arc::clone(&mixer_bus),
        Arc::clone(&prism_cc),
        Arc::clone(&show_cpu),
        Arc::clone(&midi_map),
        Arc::clone(&accent),
        Arc::clone(&background),
        Arc::clone(&note_bus),
    );
    context.provide(Arc::clone(&io_cards));
    let registry = Registry::new(context);
    launcher::install_catalog(manifests.iter().filter(|m| registry.implements(m)).map(|m| (m.name.clone(), m.category.clone(), m.description.clone())));
    let mut apps = registry.build(&manifests);

    // Every app's processor goes into the one shared engine exactly
    // once, here -- not on enter/exit -- so it keeps mixing/running
    // for the program's life regardless of which app is on screen,
    // same as the real firmware (see main.rs's own copy of this loop).
    for (_, app) in apps.iter_mut() {
        if let Some(processor) = app.audio_processor() {
            engine.add(processor);
        }
    }

    let apps = Rc::new(RefCell::new(apps));
    // Windows of apps' own, by app index (see PopoutWindow).
    let popouts: Rc<RefCell<std::collections::HashMap<usize, PopoutWindow>>> = Rc::default();
    // `None` = the home/launcher list; `Some(i)` = that app is active.
    let active: Rc<RefCell<Option<usize>>> = Rc::new(RefCell::new(None));
    let routing = Rc::new(RefCell::new(controller::performance::Routing::default()));
    let target_ids: Rc<RefCell<Vec<controller::performance::Target>>> = Rc::new(RefCell::new(Vec::new()));
    let home_list = Rc::new(RefCell::new(ParamList::new()));
    let launcher = Rc::new(RefCell::new(launcher::Launcher::default()));
    // Home's two levels: the tile grid (true) and the launcher list behind it.
    let home_tiles = Rc::new(std::cell::Cell::new(true));
    let play = Rc::new(RefCell::new(Play::new(manifests.clone())));
    let mod_sheet = Rc::new(RefCell::new(ModSheet::new()));
    let wiring = rig::Wiring { notes: Arc::clone(&note_bus), audio: Arc::clone(&audio_bus), mixer: Arc::clone(&mixer_bus), modbus: Arc::clone(&modbus) };
    let home_tile = Rc::new(std::cell::Cell::new(0usize));
    let tile_pick: Rc<std::cell::Cell<Option<usize>>> = Rc::new(std::cell::Cell::new(None));


    println!("App registry ready; creating Slint window");
    let ui = LiveHomeScreen::new().unwrap();
    {
        let names: Vec<slint::SharedString> = apps.borrow().iter().map(|(n, _)| n.as_str().into()).collect();
        ui.set_home_names(Rc::new(slint::VecModel::from(names)).into());
    }

    // Boot sequence: SZYK -> ROVE, each up for 2s or until any input,
    // then the launcher takes over -- same behavior/duration as the
    // real device's `Os::run` (see os.rs's own `SPLASH_DURATION`/
    // `SplashStage`), just driven from this timer loop instead.
    const SPLASH_DURATION: std::time::Duration = std::time::Duration::from_secs(2);
    let splash_stage: Rc<RefCell<Option<SplashStage>>> = Rc::new(RefCell::new(Some(SplashStage::Szyk)));
    let splash_deadline: Rc<RefCell<std::time::Instant>> = Rc::new(RefCell::new(std::time::Instant::now() + SPLASH_DURATION));
    ui.set_splash_active(true);
    ui.set_splash_image(logo_to_slint_image(&startup_logo::SZYK));

    // Real MIDI input, alongside the mouse -- see live_midi.rs.
    let controller = Arc::new(ControllerState::new());
    apps::grid_kit::register_with_push2();
    let _push2_device = controller::push2::Device::start(controller.clone(), master_volume.clone());
    let _midi_connections = live_midi::connect_all(Arc::clone(&controller), Arc::clone(&midi_map), Arc::clone(&modbus));

    // Real gamepad input (a PS5 DualSense via GameController.framework)
    // -- same shared `controller` the mouse-simulated knobs/pads and
    // MIDI above already feed. See gamepad.rs's own doc comment for
    // why this needs a real window (this tool has one -- `ui` below)
    // rather than working from a bare CLI process.
    #[cfg(target_os = "macos")]
    {
        let gamepad_controller = Arc::clone(&controller);
        std::thread::spawn(move || gamepad::run_gamepad_listener(gamepad_controller));
    }
    // Every other controller, on every OS (gamepad_gilrs.rs).
    {
        let gamepad_controller = Arc::clone(&controller);
        std::thread::spawn(move || gamepad_gilrs::run_gilrs_listener(gamepad_controller));
    }

    let grid_held: Rc<RefCell<[bool; 16]>> = Rc::new(RefCell::new([false; 16]));
    let grid_for_pad = Rc::clone(&grid_held);
    ui.on_pad_toggled(move |i, down| {
        grid_for_pad.borrow_mut()[i as usize] = down;
    });

    // The color wheel only means anything while Settings is the
    // active screen (it's the one app that draws `active-kind == 25`
    // in the first place) -- forwarded to whichever app that is
    // rather than a direct `SettingsApp` handle, same as every other
    // per-app callback on this shared screen.
    let apps_for_wheel = Rc::clone(&apps);
    let active_for_wheel = Rc::clone(&active);
    ui.on_theme_wheel_picked(move |x, y| {
        if let Some(idx) = *active_for_wheel.borrow() {
            apps_for_wheel.borrow_mut()[idx].1.slint_pointer_pick(x, y);
        }
    });
    // Merge touch menu edits into the normal frame so held pads/MIDI remain intact.
    let pending_parameter = Rc::new(RefCell::new(None::<(usize, i32, i32)>));
    let parameter_for_callback = Rc::clone(&pending_parameter);
    let active_for_parameters = Rc::clone(&active);
    ui.on_parameter_touched(move |row, delta| {
        if let Some(idx) = *active_for_parameters.borrow() {
            *parameter_for_callback.borrow_mut() = Some((idx, row, delta));
        }
    });
    // A touch on the mixer board, handed to the app through its Input.
    let pending_board: Rc<RefCell<Option<(usize, (i32, i32, i32))>>> = Rc::new(RefCell::new(None));
    let board_for_callback = Rc::clone(&pending_board);
    let active_for_board = Rc::clone(&active);
    ui.on_mixer_touched(move |c, d, a| {
        if let Some(idx) = *active_for_board.borrow() {
            *board_for_callback.borrow_mut() = Some((idx, (c, d, a)));
        }
    });
    // The menu's scroll rail: move the selection to the row under the finger.
    let active_for_scroll = active.clone();
    let parameter_for_scroll = Rc::clone(&pending_parameter);
    let ui_weak_scroll = ui.as_weak();
    ui.on_menu_scroll_to(move |f| {
        if let (Some(idx), Some(ui)) = (*active_for_scroll.borrow(), ui_weak_scroll.upgrade()) {
            let total = ui.get_menu_total().max(1);
            let target = (f * (total - 1) as f32).round() as i32;
            *parameter_for_scroll.borrow_mut() = Some((idx, target - ui.get_menu_top(), i32::MIN));
        }
    });
    // A touch on a slider row: the value follows the finger (left edge 0, right edge 100).
    let slide: Rc<RefCell<Option<Slide>>> = Rc::new(RefCell::new(None));
    let slide_for_cb = Rc::clone(&slide);
    let active_for_slide = active.clone();
    ui.on_menu_slid(move |row, f| {
        if let Some(idx) = *active_for_slide.borrow() {
            let mut s = slide_for_cb.borrow_mut();
            match s.as_mut() {
                Some(c) if c.idx == idx && c.row == row => { c.target = f; c.stall = 0; }
                _ => *s = Some(Slide { idx, row, target: f, gain: 0.01, last: None, stall: 0 }),
            }
        }
    });
    // A page segment: go to that page's first row.
    let active_for_page = active.clone();
    let parameter_for_page = Rc::clone(&pending_parameter);
    let ui_weak_page = ui.as_weak();
    ui.on_menu_page_picked(move |n| {
        if let (Some(idx), Some(ui)) = (*active_for_page.borrow(), ui_weak_page.upgrade()) {
            let target = n * ui.get_menu_visible().max(1);
            *parameter_for_page.borrow_mut() = Some((idx, target - ui.get_menu_top(), i32::MIN));
        }
    });
    // Clicks on a full-screen app's picture (the Grid app's keys).
    let apps_for_dial=apps.clone();let active_for_dial=active.clone();
    ui.on_play_dial_edited(move |dial,delta| {
        if let Some(idx)=*active_for_dial.borrow() {
            edit_play_dial(apps_for_dial.borrow_mut()[idx].1.as_mut(),dial,delta);
        }
    });
    let apps_for_library=Rc::clone(&apps);let active_for_library=Rc::clone(&active);
    ui.on_library_search(move |query| {if let Some(idx)=*active_for_library.borrow(){apps_for_library.borrow_mut()[idx].1.slint_library_search(query.as_str());}});
    let apps_for_screen = Rc::clone(&apps);
    let active_for_screen = Rc::clone(&active);
    ui.on_screen_touched(move |x, y| {
        if let Some(idx) = *active_for_screen.borrow() {
            apps_for_screen.borrow_mut()[idx].1.slint_pointer_pick(x, y);
        }
    });
    // The Rove picture as a touch surface: the app gets the point in its own
    // picture coordinates (Wisp's 640x360 field, y 42..336), or (-1, -1) on release.
    let apps_for_surface = Rc::clone(&apps);
    let active_for_surface = Rc::clone(&active);
    ui.on_surface_touched(move |x, y, pressed| {
        if let Some(idx) = *active_for_surface.borrow() {
            let mut apps = apps_for_surface.borrow_mut();
            let app = apps[idx].1.as_mut();
            if pressed {
                app.slint_pointer_pick(x.clamp(0.0, 1.0) * 639.0, 42.0 + y.clamp(0.0, 1.0) * 294.0);
            } else {
                app.slint_pointer_pick(-1.0, -1.0);
            }
        }
    });

    let knob1_press: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));
    let knob2_press: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));
    let k1p = Rc::clone(&knob1_press);
    ui.on_knob1_clicked(move || { *k1p.borrow_mut() = true; });
    let k2p = Rc::clone(&knob2_press);
    ui.on_knob2_clicked(move || { *k2p.borrow_mut() = true; });

    // F1 (home)/F3 (start-stop)/F4 (jump to Mixer) -- the real device's
    // global navigation buttons (see os.rs), which work the same way
    // regardless of which app is active.
    let apps_for_f = Rc::clone(&apps);
    let active_for_f = Rc::clone(&active);
    let routing_for_f = Rc::clone(&routing);
    let launcher_for_category=launcher.clone();let list_for_category=home_list.clone();
    {
        let p = Rc::clone(&play); ui.on_play_picked(move |i| p.borrow_mut().pending.push(PlayEvent::Hub(i.max(0) as usize)));
        let p = Rc::clone(&play); ui.on_rig_picked(move |i| { if std::env::var("PLAY_TRACE").is_ok() { eprintln!("cb rig_picked {i}"); } p.borrow_mut().pending.push(PlayEvent::Rig(i.max(0) as usize)); });
        let p = Rc::clone(&play); ui.on_rig_box_picked(move |i| p.borrow_mut().pending.push(PlayEvent::Box(i.max(0) as usize)));
        let p = Rc::clone(&play); ui.on_rig_box_held(move |i| p.borrow_mut().pending.push(PlayEvent::Hold(i.max(0) as usize)));
        let p = Rc::clone(&play); ui.on_rig_save(move |copy| p.borrow_mut().pending.push(PlayEvent::Save(copy)));
        let p = Rc::clone(&play); ui.on_picker_kind(move |i| p.borrow_mut().pending.push(PlayEvent::Kind(i.max(0) as usize)));
        let p = Rc::clone(&play); ui.on_picker_item(move |i| p.borrow_mut().pending.push(PlayEvent::Item(i.max(0) as usize)));
    }
    {
        let m = Rc::clone(&mod_sheet); ui.on_rove_dial_held(move |i| m.borrow_mut().pending.push(ModEvent::Held(i.max(0) as usize)));
        let m = Rc::clone(&mod_sheet); ui.on_mod_row_picked(move |i| m.borrow_mut().pending.push(ModEvent::Row(i.max(0) as usize)));
        let m = Rc::clone(&mod_sheet); ui.on_mod_row_edited(move |i, d| m.borrow_mut().pending.push(ModEvent::Edit(i.max(0) as usize, d)));
        let m = Rc::clone(&mod_sheet); ui.on_mod_remove(move || m.borrow_mut().pending.push(ModEvent::Remove));
        let m = Rc::clone(&mod_sheet); ui.on_mod_close(move || m.borrow_mut().pending.push(ModEvent::Close));
    }
    { let t = home_tile.clone(); ui.on_home_tile_focused(move |i| t.set((i.max(0) as usize).min(HOME_TILES - 1))); }
    { let t = home_tile.clone(); let p = tile_pick.clone(); ui.on_home_tile_picked(move |i| { let i = (i.max(0) as usize).min(HOME_TILES - 1); t.set(i); p.set(Some(i)); }); }
    ui.on_home_category_picked(move |i|{launcher_for_category.borrow_mut().category=(i as usize).min(launcher::RECENT);list_for_category.borrow_mut().selected=0;});
    let list_for_scroll=home_list.clone();let apps_for_scroll=apps.clone();let launcher_for_scroll=launcher.clone();
    ui.on_home_scroll_to(move |fraction| {
        let names:Vec<_>=apps_for_scroll.borrow().iter().map(|(name,_)|name.clone()).collect();
        let count=launcher_for_scroll.borrow().indices(&names).len();
        list_for_scroll.borrow_mut().selected=(fraction.clamp(0.,1.) * count.saturating_sub(1) as f32).round() as usize;
    });
    let apps_for_open=apps.clone();let active_for_open=active.clone();let launcher_for_open=launcher.clone();
    ui.on_home_open(move |i|{if active_for_open.borrow().is_none() && i>=0 && (i as usize)<apps_for_open.borrow().len() {let i=i as usize;apps_for_open.borrow_mut()[i].1.on_enter();*active_for_open.borrow_mut()=Some(i);launcher_for_open.borrow_mut().visit(i);}});
    let launcher_for_f=launcher.clone();let list_for_f=home_list.clone();let tiles_for_f=home_tiles.clone();
    // The Deck: hold HOME, the pads are app slots. Eight pinned (saved in
    // saves/deck.json), eight most recent.
    let deck = Rc::new(RefCell::new(Deck::load()));
    let deck_for_down = Rc::clone(&deck);
    ui.on_f_down(move |i, down| {
        if std::env::var("PLAY_TRACE").is_ok() { eprintln!("cb f_down {i} {down}"); }
        if i != 0 { return; }
        let mut d = deck_for_down.borrow_mut();
        // The Deck stays up after HOME is let go; it closes when an app is picked
        // or HOME is pressed again.
        if down {
            if d.open { d.close = true; d.opened_this_hold = true; d.down_at = None; }
            else { d.down_at = Some(std::time::Instant::now()); d.opened_this_hold = false; }
        } else {
            d.down_at = None;
        }
    });
    let deck_for_pick = Rc::clone(&deck);
    ui.on_deck_picked(move |slot| { deck_for_pick.borrow_mut().pick = Some(slot as usize); });
    let deck_for_pin = Rc::clone(&deck);
    ui.on_deck_pin(move |slot| { deck_for_pin.borrow_mut().pin = Some(slot as usize); });
    let mapui = Rc::new(RefCell::new(MapUi::new()));
    {
        let m = Rc::clone(&mapui); ui.on_map_tab_picked(move |i| m.borrow_mut().pending.push(MapEvent::Tab(i.max(0) as usize)));
        let m = Rc::clone(&mapui); ui.on_map_new_patch(move || m.borrow_mut().pending.push(MapEvent::NewPatch));
        let m = Rc::clone(&mapui); ui.on_map_add_app(move || m.borrow_mut().pending.push(MapEvent::AddApp));
        let m = Rc::clone(&mapui); ui.on_map_box_dragged(move |i, dx, dy| m.borrow_mut().pending.push(MapEvent::Drag(i.max(0) as usize, dx, dy)));
        let m = Rc::clone(&mapui); ui.on_map_box_tapped(move |i| m.borrow_mut().pending.push(MapEvent::Tap(i.max(0) as usize)));
        let m = Rc::clone(&mapui); ui.on_map_box_held(move |i| m.borrow_mut().pending.push(MapEvent::Hold(i.max(0) as usize)));
        let m = Rc::clone(&mapui); ui.on_map_zoom_back(move || m.borrow_mut().pending.push(MapEvent::Back));
        let m = Rc::clone(&mapui); ui.on_map_row_tapped(move |i| m.borrow_mut().pending.push(MapEvent::Row(i.max(0) as usize)));
        let m = Rc::clone(&mapui); ui.on_map_row_held(move |i| m.borrow_mut().pending.push(MapEvent::RowHold(i.max(0) as usize)));
        let m = Rc::clone(&mapui); ui.on_map_choice_picked(move |i| m.borrow_mut().pending.push(MapEvent::Choice(i.max(0) as usize)));
        let m = Rc::clone(&mapui); ui.on_map_choices_cancel(move || m.borrow_mut().pending.push(MapEvent::Cancel));
    }
    let map_for_f = Rc::clone(&mapui);
    let deck_for_f = Rc::clone(&deck);
    let play_for_f = Rc::clone(&play);
    { let apps = Rc::clone(&apps); let active = Rc::clone(&active); ui.on_rove_action_pressed(move || { if let Some(i) = *active.borrow() { apps.borrow_mut()[i].1.rove_action(); } }); }
    ui.on_f_clicked(move |i| { if std::env::var("PLAY_TRACE").is_ok() { eprintln!("cb f_clicked {i}"); } match i {
        1 if active_for_f.borrow().is_none() && play_for_f.borrow().view != PlayView::Off => {
            let mut p = play_for_f.borrow_mut();
            match p.view {
                PlayView::Hub => p.pending.push(PlayEvent::Hub(0)),
                PlayView::Rigs => { p.view = PlayView::Hub; p.pending.push(PlayEvent::Hub(1)); }
                PlayView::Rig => { let b = p.box_sel; p.pending.push(PlayEvent::Hold(b)); }
                _ => {}
            }
        }
        2 if active_for_f.borrow().is_none() && play_for_f.borrow().view == PlayView::Rig => {
            play_for_f.borrow_mut().pending.push(PlayEvent::Item(usize::MAX)); // run/stop, see the timer
        }
        0 => {
            // A HOME press that opened the Deck is the Deck's, not Home's.
            if deck_for_f.borrow_mut().opened_this_hold { return; }
            let mut act = active_for_f.borrow_mut();
            if let Some(idx) = act.take() {
                apps_for_f.borrow_mut()[idx].1.on_exit();
                // Opened from a rig: back to the rig, not Home.
                let mut p = play_for_f.borrow_mut();
                if p.in_rig { p.in_rig = false; p.view = PlayView::Map; tiles_for_f.set(true); }
            } else if play_for_f.borrow().view == PlayView::Map {
                map_for_f.borrow_mut().pending.push(MapEvent::Back);
            } else if play_for_f.borrow().view != PlayView::Off {
                let mut p = play_for_f.borrow_mut();
                p.view = match p.view { PlayView::Picker => PlayView::Rig, PlayView::Rig => PlayView::Rigs, PlayView::Rigs => PlayView::Hub, _ => PlayView::Off };
            } else if !tiles_for_f.get() {
                // Inside the launcher list: F1 is "back" to the tiles.
                tiles_for_f.set(true);
            } else {
                // Already home -- Home itself would be a no-op here,
                // so F1 doubles as a shortcut straight to Settings.
                let settings_idx = apps_for_f.borrow().iter().position(|(_, app)| app.system_role() == Some(app::SystemRole::Settings));
                if let Some(idx) = settings_idx {
                    apps_for_f.borrow_mut()[idx].1.on_enter();
                    *act = Some(idx);
                }
            }
        }
        1 => {
            if let Some(idx) = *active_for_f.borrow() {
                if apps_for_f.borrow()[idx].1.grid_mode_label().is_some() {
                    apps_for_f.borrow_mut()[idx].1.toggle_grid_mode();
                } else {
                    routing_for_f.borrow_mut().toggle(Some(idx), &apps_for_f.borrow());
                }
            } else if tiles_for_f.get() { launcher_for_f.borrow_mut().category=0;list_for_f.borrow_mut().selected=0;tiles_for_f.set(false); } else { launcher_for_f.borrow_mut().cycle(1);list_for_f.borrow_mut().selected=0; }
        }
        2 => {
            if let Some(idx) = *active_for_f.borrow() {
                apps_for_f.borrow_mut()[idx].1.toggle_running();
            } else {launcher_for_f.borrow_mut().category=launcher::RECENT;list_for_f.borrow_mut().selected=0;tiles_for_f.set(false);}
        }
        3 => {
            let mixer_idx = apps_for_f.borrow().iter().position(|(_, app)| app.system_role() == Some(app::SystemRole::Mixer));
            if let Some(idx) = mixer_idx {
                let mut act = active_for_f.borrow_mut();
                if *act != Some(idx) {
                    if let Some(old) = *act {
                        apps_for_f.borrow_mut()[old].1.on_exit();
                    }
                    apps_for_f.borrow_mut()[idx].1.on_enter();
                    *act = Some(idx);
                }
            }
        }
        _ => {}
    } });

    bind_keyboard_selector(&ui, routing.clone(), apps.clone(), target_ids.clone(), active.clone());

    let ui_weak = ui.as_weak();
    let apps_for_timer = Rc::clone(&apps);
    let popouts_for_timer = Rc::clone(&popouts);
    let apps_for_popouts = Rc::clone(&apps);
    let active_for_timer = Rc::clone(&active);
    let grid_for_timer = Rc::clone(&grid_held);
    // A connected Push's pad and button LEDs, kept equal to the screen.
    let lights_for_timer = Rc::new(RefCell::new(pad_lights::LightSync::new(led_output::LedOutput::open_all())));
    let home_list_for_timer = Rc::clone(&home_list);
    let home_tiles_for_timer = Rc::clone(&home_tiles);
    let home_tile_for_timer = Rc::clone(&home_tile);
    let play_for_timer = Rc::clone(&play);
    let mod_for_timer = Rc::clone(&mod_sheet);
    let slide_for_timer = Rc::clone(&slide);
    let gens_for_timer: Rc<RefCell<Vec<GenMod>>> = Rc::new(RefCell::new(Vec::new()));
    let modbus_for_mod = Arc::clone(&modbus);
    let mixer_for_play = Arc::clone(&mixer_bus);
    let tile_pick_for_timer = Rc::clone(&tile_pick);
    let launcher_for_timer=launcher.clone();
    let deck_for_timer=Rc::clone(&deck);
    let map_for_timer=Rc::clone(&mapui);
    let mut previous_visit=None;
    let routing_for_timer = Rc::clone(&routing);
    let target_ids_for_timer = target_ids.clone();
    let engine_for_timer = Arc::clone(&engine);
    let show_cpu_for_timer = Arc::clone(&show_cpu);
    let accent_for_timer = Arc::clone(&accent);
    let background_for_timer = Arc::clone(&background);
    let timer = slint::Timer::default();
    let stick_repeat = std::time::Duration::from_millis(120);
    let mut last_stick_step = std::time::Instant::now() - stick_repeat;
    let mut nav_run: (i32, std::time::Instant, u32) = (0, std::time::Instant::now(), 0);
    let mut push2_ui = controller::push2::Host::new(controller.clone());
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(33), move || {
        audio_host.poll(&device_state);
        let Some(ui) = ui_weak.upgrade() else { return };
        ui.set_audio_connected(audio_host.is_connected());

        // Apps with a window of their own (O&C's modules): open, update or close it.
        {
            let mut windows = popouts_for_timer.borrow_mut();
            let mut apps_ref = apps_for_timer.borrow_mut();
            for (i, (_, app)) in apps_ref.iter_mut().enumerate() {
                match app.popout() {
                    Some((title, frame)) => {
                        let w = windows.entry(i).or_insert_with(|| {
                            let w = PopoutWindow::new().unwrap();
                            let apps = Rc::clone(&apps_for_popouts);
                            w.on_key(move |key, pressed| {
                                if let Some((_, app)) = apps.borrow_mut().get_mut(i) {
                                    app.popout_key(key.as_str(), pressed);
                                }
                            });
                            let apps = Rc::clone(&apps_for_popouts);
                            w.window().on_close_requested(move || {
                                if let Some((_, app)) = apps.borrow_mut().get_mut(i) {
                                    app.popout_closed();
                                }
                                slint::CloseRequestResponse::HideWindow
                            });
                            w.show().ok();
                            w
                        });
                        w.set_window_title(title.into());
                        if let Some(image) = rgba_frame_to_slint_image(&frame.frame_rgba, frame.width, frame.height) {
                            w.set_frame(image);
                        }
                    }
                    None => {
                        if let Some(w) = windows.remove(&i) {
                            w.hide().ok();
                        }
                    }
                }
            }
        }

        let show_cpu = show_cpu_for_timer.load(std::sync::atomic::Ordering::Relaxed);
        ui.set_cpu_visible(show_cpu);
        if show_cpu {
            ui.set_cpu_load_pct(engine_for_timer.load() * 100.0);
        }

        // Default: the live ThemeColor wheel drives the whole screen,
        // same as before -- this is what the home/launcher list and
        // Settings' own screen keep using. Below, once we know which
        // app (if any) is active, a redesigned app's own fixed
        // palette overrides live-accent/live-bg/live-ink instead, so
        // the wheel only ever recolors the menu, per the user's
        // "keep that for the menu" instruction.
        let (ar, ag, ab) = accent_for_timer.rgb();
        let (br, bg, bb) = background_for_timer.rgb();
        ui.set_live_accent(slint::Color::from_rgb_u8(ar, ag, ab));
        ui.set_live_bg(slint::Color::from_rgb_u8(br, bg, bb));
        ui.set_live_ink(slint::Color::from_rgb_u8(255, 255, 255));
        ui.set_theme_accent_swatch(slint::Color::from_rgb_u8(ar, ag, ab));
        ui.set_theme_bg_swatch(slint::Color::from_rgb_u8(br, bg, bb));

        let midi_k1 = controller.take_knob1_delta();
        let midi_k2 = controller.take_knob2_delta();
        // A play-surface app on screen takes the stick, shoulders, depth
        // sensors and MIDI keyboard as instrument controls (see
        // App::play_surface); otherwise they keep navigating as before.
        let capture_keyboard = routing_for_timer.borrow().captures_keyboard(*active_for_timer.borrow(), &apps_for_timer.borrow());
        controller.set_keyboard_target_active(capture_keyboard);
        let play_surface = active_for_timer.borrow().is_some_and(|i| apps_for_timer.borrow()[i].1.play_surface());
        controller.set_play_surface(play_surface);
        ui.set_play_surface(play_surface);
        // The spring-return stick repeats on its dominant axis after a dead zone.
        // Discrete navigation bypasses the encoder ticks-per-row setting.
        let x = if play_surface { 0.0 } else { ui.get_live_stick_x() };
        let y = if play_surface { 0.0 } else { ui.get_live_stick_y() };
        let mut stick_nav = 0;
        let mut stick_edit = 0;
        let push = x.abs().max(y.abs());
        // Pushed further, it repeats faster: just past the dead zone about five a second, fully pushed about sixteen.
        let stick_interval = std::time::Duration::from_millis((200.0 - 140.0 * ((push - 0.35) / 0.65).clamp(0.0, 1.0)) as u64);
        if push <= 0.35 {
            last_stick_step = std::time::Instant::now() - stick_repeat;
        } else if last_stick_step.elapsed() >= stick_interval {
            if x.abs() > y.abs() { stick_edit = if x > 0.0 { 1 } else { -1 }; }
            else { stick_nav = if y > 0.0 { 1 } else { -1 }; }
            last_stick_step = std::time::Instant::now();
        }
        // Holding up or down speeds up: the first presses move one row, a longer hold two, then four, then eight.
        let raw_navigation = ui.get_navigation_delta() + stick_nav + controller.take_nav_delta();
        let navigation = if raw_navigation != 0 {
            let dir = raw_navigation.signum();
            if nav_run.0 == dir && nav_run.1.elapsed() < std::time::Duration::from_millis(350) { nav_run.2 += 1; } else { nav_run.2 = 0; }
            nav_run.0 = dir; nav_run.1 = std::time::Instant::now();
            raw_navigation * match nav_run.2 { 0..=5 => 1, 6..=14 => 2, 15..=29 => 4, _ => 8 }
        } else { 0 };
        ui.set_navigation_delta(0);
        let k1 = ui.get_knob1_delta().round() as i32 + midi_k1;
        let k2 = ui.get_knob2_delta().round() as i32 + midi_k2 + stick_edit;
        let nav_x = ui.get_nav_x_delta() + stick_edit + controller.take_nav_x();
        ui.set_nav_x_delta(0);
        ui.set_knob1_delta(0.0);
        ui.set_knob2_delta(0.0);
        // Retain encoder state for MIDI/API compatibility; the new shell has no knobs.
        const DEG_PER_TICK: f32 = 1.4 * 4.0;
        if midi_k1 != 0 {
            ui.set_live_knob1_angle(ui.get_live_knob1_angle() + midi_k1 as f32 * DEG_PER_TICK);
        }
        if midi_k2 != 0 {
            ui.set_live_knob2_angle(ui.get_live_knob2_angle() + midi_k2 as f32 * DEG_PER_TICK);
        }
        let press1 = std::mem::take(&mut *knob1_press.borrow_mut()) || controller.take_knob1_press();
        let press2 = std::mem::take(&mut *knob2_press.borrow_mut()) || controller.take_knob2_press();
        let grid: [bool; 16] = std::array::from_fn(|i| grid_for_timer.borrow()[i] || controller.pad_down(i));

        // Boot sequence: any input at all dismisses it outright (not
        // just advancing to the next stage), same as the real
        // device's own `any_input` check in os.rs. A timeout instead
        // advances SZYK -> ROVE -> the launcher.
        let splash_stage_now = *splash_stage.borrow(); // a separate `let` so this `Ref` guard drops immediately, not extended across the whole `if let` body below (which would deadlock the `borrow_mut()` inside it)
        if let Some(stage) = splash_stage_now {
            let any_input = navigation != 0 || k1 != 0 || k2 != 0 || press1 || press2 || grid.iter().any(|&p| p);
            let next_stage = if any_input {
                None
            } else if std::time::Instant::now() >= *splash_deadline.borrow() {
                match stage {
                    SplashStage::Szyk => Some(SplashStage::Rove),
                    SplashStage::Rove => None,
                }
            } else {
                Some(stage)
            };
            if next_stage != Some(stage) {
                *splash_stage.borrow_mut() = next_stage;
                match next_stage {
                    Some(SplashStage::Szyk) => unreachable!("never advances backward to Szyk"),
                    Some(SplashStage::Rove) => {
                        ui.set_splash_is_szyk(false);
                        ui.set_splash_image(logo_to_slint_image(&startup_logo::ROVE));
                        *splash_deadline.borrow_mut() = std::time::Instant::now() + SPLASH_DURATION;
                    }
                    None => ui.set_splash_active(false),
                }
            }
            if next_stage.is_some() {
                return; // still showing a splash stage -- skip every other per-frame update below
            }
        }

        // Physical F-button presses (Push 2's top row / a mapped
        // controller) -- `set_top` only stores the press; nothing
        // was ever polling it, so it never reached `f-clicked`.
        for i in 0..4 {
            if controller.take_top(i) {
                ui.invoke_f_clicked(i as i32);
            }
        }

        let mut apps_ref = apps_for_timer.borrow_mut();

        push2_ui.update_targets(&mut routing_for_timer.borrow_mut(), *active_for_timer.borrow(), &apps_ref);
        controller.set_keyboard_target_active(routing_for_timer.borrow().captures_keyboard(*active_for_timer.borrow(), &apps_ref));
        let options = controller::performance::Routing::options(&apps_ref);
        if *target_ids_for_timer.borrow() != options {
            ui.set_keyboard_options(Rc::new(slint::VecModel::from(controller::performance::Routing::option_names(&apps_ref).into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
            *target_ids_for_timer.borrow_mut() = options.clone();
        }
        let choice = options.iter().position(|i| *i == routing_for_timer.borrow().selection()).unwrap_or(0) as i32;
        if ui.get_keyboard_choice() != choice { ui.set_keyboard_choice(choice); }
        let target_label = routing_for_timer.borrow().pinned().and_then(|i| apps_ref.get(i)).map(|(name,_)| name.clone()).unwrap_or_default();
        ui.set_midi_target_label(target_label.into());
        ui.set_has_settings(apps_ref.iter().any(|(_,a)| a.system_role() == Some(app::SystemRole::Settings)));
        ui.set_has_mixer(apps_ref.iter().any(|(_,a)| a.system_role() == Some(app::SystemRole::Mixer)));
        let is_home = active_for_timer.borrow().is_none();
        ui.set_on_home(is_home);

        let home_pressed = controller.take_home();
        if home_pressed && !is_home {
            drop(apps_ref);
            ui.invoke_f_clicked(0);
            return;
        }
        // Home pressed inside the launcher list goes back to the tiles.
        if home_pressed && is_home && !home_tiles_for_timer.get() {
            home_tiles_for_timer.set(true);
        }
        let clicks = ui.get_live_stick_clicks();
        let (l1p, r1p) = (ui.get_l1_presses(), ui.get_r1_presses());
        ui.set_live_stick_clicks(0); ui.set_l1_presses(0); ui.set_r1_presses(0);
        let surface = controller.play_surface_input(Input {
            grid,
            pad_pressure: std::array::from_fn(|i| if grid[i] { let real = controller.pad_pressure[i].get(); if real > 0. { real } else { app::SIM_PAD_PRESSURE } } else { 0. }),
            stick: [ui.get_live_stick_x(), -ui.get_live_stick_y()],
            stick_click: clicks > 0,
            hands: [ui.get_live_hand_l(), ui.get_live_hand_r()],
            shoulders: [ui.get_live_l1_held(), ui.get_live_r1_held()],
            shoulder_press: [l1p > 0, r1p > 0],
            ..Default::default()
        });
        let mut input = Input { navigation_steps: navigation, knob1: k1, knob2: k2, nav_x, knob1_press: press1, knob2_press: press2, ..surface };
        // In a play app's menu L1 does nothing: its play-view jobs (peek, set a dial) have no dials to act on there.
        if let Some(i) = *active_for_timer.borrow() {
            if apps_ref[i].1.play_surface() && apps_ref[i].1.play_column().is_none() {
                input.shoulder_press[0] = false; input.shoulders[0] = false;
            }
        }
        // The mod sheet takes the keys while it is open.
        {
            let mut m = mod_for_timer.borrow_mut();
            if m.open {
                if input.navigation_steps != 0 { let s = m.sel as i32 + input.navigation_steps.signum(); m.sel = s.rem_euclid(4) as usize; }
                let turn = if input.nav_x != 0 { input.nav_x.signum() } else { input.knob2.signum() };
                if turn != 0 { let sel = m.sel; m.pending.push(ModEvent::Edit(sel, turn)); }
                if input.knob1_press { m.pending.push(ModEvent::Close); }
                input.navigation_steps = 0; input.nav_x = 0; input.knob1 = 0; input.knob2 = 0; input.knob1_press = false; input.knob2_press = false;
            }
        }
        // The Deck takes the pads while it is open; a jump leaves the current app.
        {
            let mut d = deck_for_timer.borrow_mut();
            let names_all: Vec<String> = apps_ref.iter().map(|(n, _)| n.clone()).collect();
            let recent: Vec<String> = launcher_for_timer.borrow().recent.iter().filter_map(|i| names_all.get(*i).cloned()).collect();
            let current = active_for_timer.borrow().and_then(|i| names_all.get(i).cloned());
            if !d.open && d.down_at.is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(220)) {
                d.open = true;
                d.opened_this_hold = true;
                d.prev_grid = input.grid;
                ui.set_deck_open(true);
            }
            if d.close {
                d.close = false;
                if d.open { d.open = false; ui.set_deck_open(false); }
            }
            let mut jump: Option<String> = None;
            if d.open {
                let slots = d.slots(&recent, current.as_deref());
                let dn: Vec<String> = slots.iter().map(|s| s.clone().unwrap_or_default()).collect();
                let dp: Vec<String> = (0..16).map(|i| (i < 8 && d.pinned[i].is_some()).to_string()).collect();
                if changed("deck_names", &dn) { ui.set_deck_names(Rc::new(slint::VecModel::from(dn.iter().map(|s| slint::SharedString::from(s.clone())).collect::<Vec<_>>())).into()); }
                if changed("deck_pinned", &dp) { ui.set_deck_pinned(Rc::new(slint::VecModel::from((0..16).map(|i| i < 8 && d.pinned[i].is_some()).collect::<Vec<_>>())).into()); }
                d.current_slot = slots.iter().position(|s| s.is_some() && *s == current);
                ui.set_deck_current(d.current_slot.map(|i| i as i32).unwrap_or(-1));
                d.shown = slots.clone();
                // Pads: a press picks the slot; a long press on a pinned row pins the current app.
                let now = std::time::Instant::now();
                let mut pressed = -1;
                for pad in 0..16 {
                    let slot = (pad / 4) * 4 + pad % 4; // the pad grid is the slot grid, row 0 on top
                    if input.grid[pad] { pressed = slot as i32; }
                    if input.grid[pad] && !d.prev_grid[pad] { d.pad_down[pad] = Some(now); }
                    if !input.grid[pad] && d.prev_grid[pad] {
                        if let Some(t) = d.pad_down[pad].take() {
                            if t.elapsed() < std::time::Duration::from_millis(650) { d.pick = Some(slot); }
                        }
                    }
                    if input.grid[pad] && d.pad_down[pad].is_some_and(|t| t.elapsed() >= std::time::Duration::from_millis(650)) {
                        d.pad_down[pad] = None;
                        d.pin = Some(slot);
                    }
                }
                ui.set_deck_pressed(pressed);
                d.prev_grid = input.grid;
                input.grid = [false; 16];
                if let Some(slot) = d.pin.take() {
                    if slot < 8 {
                        if let Some(name) = current.clone() {
                            d.pinned[slot] = if d.pinned[slot].as_deref() == Some(name.as_str()) { None } else { Some(name) };
                            d.save();
                        }
                    }
                }
                if let Some(slot) = d.pick.take() {
                    jump = slots.get(slot).cloned().flatten();
                    d.open = false;
                    ui.set_deck_open(false);
                }
            } else {
                d.pick = None;
                d.pin = None;
            }
            drop(d);
            // The Mixer's strip names ask for a jump too.
            if jump.is_none() {
                if let Some(idx) = *active_for_timer.borrow() {
                    jump = apps_ref[idx].1.take_jump();
                }
            }
            if let Some(name) = jump {
                if let Some(idx) = apps_ref.iter().position(|(n, _)| *n == name) {
                    let cur = *active_for_timer.borrow();
                    if cur != Some(idx) {
                        if let Some(old) = cur { apps_ref[old].1.on_exit(); }
                        apps_ref[idx].1.on_enter();
                        ui.set_active_app_name(apps_ref[idx].0.as_str().into());
                        *active_for_timer.borrow_mut() = Some(idx);
                        launcher_for_timer.borrow_mut().visit(idx);
                        ui.set_on_home(false);
                    }
                }
            }
        }
        run_generic_mods(&mut gens_for_timer.borrow_mut(), &mut apps_ref, &modbus_for_mod);
        push2_ui.performance(&mut input);
        let held_grid = input.grid;
        let mut input = routing_for_timer.borrow_mut().route(*active_for_timer.borrow(), &mut apps_ref, input);
        let parameter_touch = pending_parameter.borrow_mut().take();
        let board_touch = pending_board.borrow_mut().take();
        for (_, app) in apps_ref.iter_mut() { app.background_tick(); }
        let play_idx = routing_for_timer.borrow().target(*active_for_timer.borrow());
        let overlay = play_idx.map(|i| apps_ref[i].1.grid_led_overlay());
        push2_ui.performance_overlay(overlay);

        if is_home {
            push2_ui.home();
            // Reset any bespoke visual left over from whichever app
            // was last active, but keep driving the pads if something
            // is pinned (see F2) -- browsing the launcher list
            // shouldn't cut off an instrument you're still playing.
            ui.set_active_kind(0);
            ui.set_grid_mode_label("".into());
            ui.set_transport_action("".into());
            if !home_tiles_for_timer.get() { ui.set_hint_text(app::hints::HOME.into()); }
            ui.set_transport_label("".into());
            ui.set_pad_lock_available(false);
            let deck_pads = deck_for_timer.borrow().pad_lights();
            show_pads(&ui, &mut lights_for_timer.borrow_mut(), pad_lights::compose(deck_pads.unwrap_or_else(|| overlay.unwrap_or([led_output::PadColor::Off; 16])), held_grid));

            // Home follows the Settings colour wheel (accent + background); only the ink is fixed.
            ui.set_live_ink(slint::Color::from_rgb_u8(237,237,237));
            let names_all:Vec<_>=apps_ref.iter().map(|(n,_)|n.clone()).collect();
            let mut browser=launcher_for_timer.borrow_mut();let mut list=home_list_for_timer.borrow_mut();
            ui.set_home_tiles(home_tiles_for_timer.get());
            let play_view = play_for_timer.borrow().view;
            if std::env::var("PLAY_TRACE").is_ok() { thread_local!{ static LAST: std::cell::Cell<u8> = std::cell::Cell::new(99); } let v = play_view as u8; if LAST.with(|l| l.replace(v)) != v { eprintln!("tick: play_view={v} is_home={}", is_home); } }
            if play_view != PlayView::Off {
                let mut p = play_for_timer.borrow_mut();
                let dx = if nav_x != 0 { nav_x.signum() } else { k2.signum() };
                let events: Vec<PlayEvent> = std::mem::take(&mut p.pending);
                if std::env::var("PLAY_TRACE").is_ok() && (!events.is_empty() || press1 || dx != 0) { eprintln!("play: view={:?} events={} press1={} dx={}", p.view as u8, events.len(), press1, dx); }
                let mut open_app: Option<String> = None;
                let mut apply_now = false;
                let mut toggle_run = false;
                match p.view {
                    PlayView::Hub => {
                        if dx != 0 { p.hub_sel = (p.hub_sel as i32 + dx).rem_euclid(2) as usize; }
                        let mut pick = if press1 { Some(p.hub_sel) } else { None };
                        for e in events { if let PlayEvent::Hub(i) = e { pick = Some(i); } }
                        match pick {
                            Some(0) => { p.view = PlayView::Map; }
                            Some(1) => { p.view = PlayView::Off; browser.category = 0; list.selected = 0; home_tiles_for_timer.set(false); }
                            _ => {}
                        }
                    }
                    PlayView::Rigs => {
                        let n = p.book.rigs.len() + 1;
                        if dx != 0 { p.rig_sel = (p.rig_sel as i32 + dx).rem_euclid(n as i32) as usize; }
                        if navigation != 0 { p.rig_sel = (p.rig_sel as i32 + 3 * navigation.signum()).rem_euclid(n as i32) as usize; }
                        let mut pick = if press1 { Some(p.rig_sel) } else { None };
                        for e in events { if let PlayEvent::Rig(i) = e { pick = Some(i); } }
                        if let Some(i) = pick { p.open_rig(i); apply_now = p.view == PlayView::Rig; }
                    }
                    PlayView::Rig => {
                        let boxes = p.boxes(&mixer_for_play);
                        let n = boxes.len().max(1);
                        if dx != 0 { p.box_sel = (p.box_sel as i32 + dx).rem_euclid(n as i32) as usize; }
                        if navigation != 0 {
                            // Up/down between the chain and the movers.
                            let top = boxes.iter().filter(|b| b.kind <= 3).count();
                            p.box_sel = if p.box_sel < top { (top + p.box_sel.min(n - top - 1)).min(n - 1) } else { (p.box_sel - top).min(top - 1) };
                        }
                        let mut tap = if press1 { Some(p.box_sel) } else { None };
                        let mut hold = None;
                        for e in events {
                            match e {
                                PlayEvent::Box(i) => tap = Some(i),
                                PlayEvent::Hold(i) => hold = Some(i),
                                PlayEvent::Save(copy) => p.save(copy),
                                PlayEvent::Item(usize::MAX) => toggle_run = true,
                                _ => {}
                            }
                        }
                        if press2 { p.save(false); }
                        if let Some(i) = hold {
                            if let Some(b) = boxes.get(i) { p.box_sel = i; let slot = b.slot; if b.kind != 3 { p.pick(slot); } }
                        } else if let Some(i) = tap {
                            if let Some(b) = boxes.get(i) {
                                p.box_sel = i;
                                match b.kind {
                                    2 | 5 => { let slot = b.slot; p.pick(slot); }
                                    0 if p.draft.as_ref().is_some_and(|r| r.voice.is_none()) => p.pick(Slot::Voice),
                                    3 => open_app = Some("Mixer".into()),
                                    _ => open_app = Some(b.title.clone()),
                                }
                            }
                        }
                    }
                    PlayView::Picker => {
                        let kinds = p.picker_kinds().len().max(1);
                        let items = p.picker_items().len().max(1);
                        if dx < 0 { p.kind_sel = (p.kind_sel + kinds - 1) % kinds; p.item_sel = 0; }
                        if dx > 0 { p.kind_sel = (p.kind_sel + 1) % kinds; p.item_sel = 0; }
                        if navigation != 0 { p.item_sel = (p.item_sel as i32 + navigation.signum()).rem_euclid(items as i32) as usize; }
                        let mut choose = if press1 { Some(p.item_sel) } else { None };
                        for e in events {
                            match e {
                                PlayEvent::Kind(i) => { p.kind_sel = i.min(kinds - 1); p.item_sel = 0; }
                                PlayEvent::Item(i) if i != usize::MAX => choose = Some(i),
                                _ => {}
                            }
                        }
                        if let Some(i) = choose { p.choose(i); apply_now = true; }
                    }
                    PlayView::Map => {
                        let mut leave = false;
                        { let mut m = map_for_timer.borrow_mut(); map_frame(&ui, &mut m, &p.roles, &mut apps_ref, &wiring, &mut open_app, &mut leave); }
                        if leave { p.view = PlayView::Hub; }
                    }
                    PlayView::Off => {}
                }
                // Make the rig true on the device whenever it changes.
                if apply_now {
                    if let Some(r) = p.draft.clone() {
                        // Another rig was wired: undo it first, so two rigs never fight over the mixer.
                        if let Some(prev) = p.applied.take() {
                            if prev.name != r.name { rig::release(&prev, &mut apps_ref, &wiring); }
                        }
                        p.applied = Some(r.clone());
                        let problems = rig::apply(&r, &mut apps_ref, &p.roles, &wiring);
                        p.status = if problems.is_empty() { String::new() } else { problems.join(" \u{B7} ") };
                        p.recent = r.name.clone();
                        if let Some(v) = &r.voice {
                            if let Some(idx) = apps_ref.iter().position(|(n, _)| n == v) {
                                routing_for_timer.borrow_mut().set_selection(controller::performance::Target::Instrument(idx), &apps_ref);
                            }
                        }
                    }
                }
                if toggle_run {
                    if let Some(r) = p.draft.clone() {
                        if rig::running(&r, &apps_ref) || p.applied.as_ref() == Some(&r) {
                            rig::release(&r, &mut apps_ref, &wiring);
                            routing_for_timer.borrow_mut().set_selection(controller::performance::Target::FollowScreen, &apps_ref);
                            p.applied = None;
                            p.status = "stopped \u{B7} the voice is heard on its own again".into();
                        } else {
                            let problems = rig::apply(&r, &mut apps_ref, &p.roles, &wiring);
                            p.status = if problems.is_empty() { String::new() } else { problems.join(" \u{B7} ") };
                            p.applied = Some(r);
                        }
                    }
                }
                // The screen.
                ui.set_play_view(match p.view { PlayView::Off => 0, PlayView::Hub => 1, PlayView::Rigs => 2, PlayView::Rig => 3, PlayView::Picker => 4, PlayView::Map => 5 });
                ui.set_play_sel(p.hub_sel as i32);
                ui.set_play_recent(p.recent.as_str().into());
                let strings = |v: Vec<String>| -> slint::ModelRc<slint::SharedString> { Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into() };
                match p.view {
                    PlayView::Rigs => {
                        let mut names: Vec<String> = p.book.rigs.iter().map(|r| r.name.clone()).collect();
                        let mut chains: Vec<String> = p.book.rigs.iter().map(|r| r.chain_text()).collect();
                        let mut tags: Vec<String> = p.book.rigs.iter().map(|r| if rig::running(r, &apps_ref) || p.applied.as_ref().is_some_and(|a| a.name == r.name) { "\u{25CF} RUNNING".into() } else if r.preset { "PRESET".into() } else { "YOURS".into() }).collect();
                        names.push("+ NEW RIG".into()); chains.push("pick a voice first".into()); tags.push(String::new());
                        if changed("rig_names", &names) { ui.set_rig_names(strings(names)); } if changed("rig_chains", &chains) { ui.set_rig_chains(strings(chains)); } if changed("rig_tags", &tags) { ui.set_rig_tags(strings(tags)); }
                        ui.set_rig_sel(p.rig_sel as i32);
                        ui.set_hint_text("\u{2191}\u{2193}\u{25C0}\u{25B6} BROWSE \u{B7} SELECT OPEN \u{B7} F2 APPS".into());
                    }
                    PlayView::Rig => {
                        let boxes = p.boxes(&mixer_for_play);
                        let model: Vec<RigBox> = boxes.iter().map(|b| RigBox { kind: b.kind, label: b.label.as_str().into(), title: b.title.as_str().into(), sub: b.sub.as_str().into() }).collect();
                        let key: Vec<String> = model.iter().map(|b| format!("{}|{}|{}|{}", b.kind, b.label, b.title, b.sub)).collect(); if changed("rig_boxes", &key) { ui.set_rig_boxes(Rc::new(slint::VecModel::from(model)).into()); }
                        ui.set_rig_box_sel(p.box_sel as i32);
                        ui.set_rig_top(boxes.iter().filter(|b| b.kind <= 3).count() as i32);
                        let r = p.draft.as_ref();
                        ui.set_rig_name(r.map(|r| r.name.clone()).unwrap_or_default().into());
                        ui.set_rig_running(r.is_some_and(|r| rig::running(r, &apps_ref) || p.applied.as_ref() == Some(r)));
                        ui.set_rig_preset(r.is_some_and(|r| r.preset));
                        ui.set_rig_status(p.status.as_str().into());
                        ui.set_rig_pads(format!("PADS \u{B7} {}", r.and_then(|r| r.voice.clone()).unwrap_or_else(|| "\u{2014}".into()).to_uppercase()).into());
                        ui.set_hint_text("\u{25C0}\u{25B6}\u{2191}\u{2193} PICK A BOX \u{B7} SELECT OPENS IT \u{B7} F2 SWAP \u{B7} F3 RUN/STOP \u{B7} KNOB 2 SAVES".into());
                    }
                    PlayView::Picker => {
                        { let v = p.picker_kinds(); if changed("picker_kinds", &v) { ui.set_picker_kinds(strings(v)); } }
                        ui.set_picker_kind_sel(p.kind_sel as i32);
                        let items = p.picker_items();
                        { let v: Vec<String> = items.iter().map(|(n, _)| n.clone()).collect(); if changed("picker_items", &v) { ui.set_picker_items(strings(v)); } }
                        { let v: Vec<String> = items.iter().map(|(_, d)| d.clone()).collect(); if changed("picker_descs", &v) { ui.set_picker_descs(strings(v)); } }
                        ui.set_picker_item_sel(p.item_sel as i32);
                        let voice = p.draft.as_ref().and_then(|r| r.voice.clone()).unwrap_or_else(|| "the voice".into());
                        ui.set_picker_title(match (p.slot, p.kind_sel) { (Slot::Voice, _) => "APPS THAT TAKE NOTES AND MAKE SOUND".into(), (Slot::Effect(_) | Slot::NewEffect, _) => "EFFECTS \u{B7} AFTER THE VOICE".into(), (_, 0) => format!("APPS THAT PLAY NOTES \u{B7} INTO {}", voice.to_uppercase()), (_, 1) => "DIALS A LANE CAN MOVE".into(), _ => format!("DIALS THAT FOLLOW {}", voice.to_uppercase()) }.into());
                        ui.set_picker_note("The list only shows what fits this slot. Picking one starts it, routes it, and brings you back to the rig.".into());
                        ui.set_hint_text("\u{25C0}\u{25B6} KIND \u{B7} \u{2191}\u{2193} ITEM \u{B7} SELECT ADD \u{B7} F1 BACK".into());
                    }
                    _ => { ui.set_hint_text("\u{25C0}\u{25B6} CHOOSE \u{B7} SELECT OPEN \u{B7} F1 HOME".into()); }
                }
                drop(p);
                // Opening an app from the rig.
                if let Some(name) = open_app {
                    if let Some(idx) = apps_ref.iter().position(|(n, _)| n == &name) {
                        play_for_timer.borrow_mut().in_rig = true;
                        apps_ref[idx].1.on_enter(); ui.set_active_app_name(apps_ref[idx].0.as_str().into()); *active_for_timer.borrow_mut() = Some(idx); browser.visit(idx);
                    }
                }
                ui.set_in_rig(play_for_timer.borrow().in_rig);
            } else if home_tiles_for_timer.get() {
                ui.set_play_view(0);
                // The tile grid: D-pad moves, OK (or a tap on the focused tile) opens.
                let mut sel = home_tile_for_timer.get().min(HOME_TILES - 1);
                let dx = if nav_x != 0 { nav_x.signum() } else { k2.signum() };
                if dx != 0 { sel = sel / 4 * 4 + ((sel % 4) as i32 + dx).rem_euclid(4) as usize; }
                if navigation != 0 { sel = (sel + 4) % HOME_TILES; }
                home_tile_for_timer.set(sel);
                let pick = tile_pick_for_timer.take().or(if press1 { Some(sel) } else { None });
                ui.set_home_tile(sel as i32);
                ui.set_home_total(names_all.len() as i32);
                ui.set_hint_text(home_tile_hint(sel, names_all.len()).into());
                if let Some(tile) = pick {
                    match home_tile_action(tile) {
                        HomeTileAction::Play => { play_for_timer.borrow_mut().view = PlayView::Hub; }
                        HomeTileAction::List(category) => { browser.category = category; list.selected = 0; home_tiles_for_timer.set(false); }
                        HomeTileAction::App(name) => {
                            if let Some(idx) = apps_ref.iter().position(|(n, _)| n == name) { apps_ref[idx].1.on_enter(); ui.set_active_app_name(apps_ref[idx].0.as_str().into()); *active_for_timer.borrow_mut() = Some(idx); browser.visit(idx); }
                        }
                        HomeTileAction::Role(role) => {
                            if let Some(idx) = apps_ref.iter().position(|(_, a)| a.system_role() == Some(role)) { apps_ref[idx].1.on_enter(); ui.set_active_app_name(apps_ref[idx].0.as_str().into()); *active_for_timer.borrow_mut() = Some(idx); browser.visit(idx); }
                        }
                    }
                }
            } else {
            if k2!=0 {browser.cycle(k2.signum());list.selected=0;}
            let indices=browser.indices(&names_all);
            list.selected=list.selected.min(indices.len().saturating_sub(1));
            list.navigate(k1,indices.len(),nav_speed.get() as i32);list.navigate_steps(navigation,indices.len());
            if press1 && !indices.is_empty(){let idx=indices[list.selected];apps_ref[idx].1.on_enter();ui.set_active_app_name(apps_ref[idx].0.as_str().into());*active_for_timer.borrow_mut()=Some(idx);browser.visit(idx);}
            let(start,end)=list.centered_scroll_window(HOME_VISIBLE_ROWS,indices.len());
            ui.set_home_offset(start as i32);ui.set_home_selected(list.selected.saturating_sub(start) as i32);ui.set_home_more_above(start>0);ui.set_home_more_below(end<indices.len());
            ui.set_home_names(Rc::new(slint::VecModel::from(indices[start..end].iter().map(|i|slint::SharedString::from(names_all[*i].as_str())).collect::<Vec<_>>())).into());
            ui.set_home_ids(Rc::new(slint::VecModel::from(indices[start..end].iter().map(|i|*i as i32).collect::<Vec<_>>())).into());
            ui.set_home_running(Rc::new(slint::VecModel::from(indices[start..end].iter().map(|i|apps_ref[*i].1.running()==Some(true)).collect::<Vec<_>>())).into());
            ui.set_home_category(browser.category as i32);ui.set_home_total(names_all.len() as i32);ui.set_home_count(indices.len() as i32);
            let name=indices.get(list.selected).map(|i|names_all[*i].as_str()).unwrap_or("");
            ui.set_home_title(name.into());ui.set_home_description(if name.is_empty(){"Open an app to add it to your recent list.".to_string()}else{launcher::description(name)}.into());ui.set_home_family(if name.is_empty(){"WELCOME"}else{launcher::CATEGORIES[launcher::category(name)]}.into());
            }
        } else {
            let idx = active_for_timer.borrow().unwrap();
            if previous_visit!=Some(idx){launcher_for_timer.borrow_mut().visit(idx);previous_visit=Some(idx);}
            // A redesigned app overrides the ThemeColor default set
            // above with its own fixed identity -- see `app_palette`.
            // Apps with no entry there (Settings, plus any not yet
            // redesigned) keep following the live wheel.
            if let Some((pbg, pink, paccent, _pdim)) = app_palette(apps_ref[idx].0.as_str()) {
                ui.set_live_accent(paccent);
                ui.set_live_bg(pbg);
                ui.set_live_ink(pink);
            }
            // Set every tick (not just on the home-list transition
            // that first entered an app) -- F1/F2/F4's own shortcuts
            // jump straight into an app without going through that
            // path, so the title would otherwise keep showing
            // whatever app was active before.
            ui.set_active_app_name(apps_ref[idx].0.as_str().into());
            let app_name = apps_ref[idx].0.clone();
            // A plain menu has the whole screen: show many rows. Instrument screens keep a short list.
            let visible_rows = if ui.get_active_kind() == 0 { WIDE_MENU_ROWS } else { VISIBLE_ROWS };
            let app = &mut apps_ref[idx].1;
            push2_ui.prepare(&app_name, app.as_mut(), &mut input);
            if let Some((target, touch)) = board_touch {
                if target == idx { input.board_touch = Some(touch); }
            }
            let wide_menu = ui.get_active_kind() == 0;
            {
                let mut sl = slide_for_timer.borrow_mut();
                let mut done = false;
                if let Some(c) = sl.as_mut() {
                    if c.idx != idx { done = true; } else {
                        let (rows, selected, _, _, _, _) = menu_window(app.as_mut(), wide_menu, visible_rows);
                        let levels = app.slint_levels(visible_rows);
                        let r = c.row as usize;
                        let cur = levels.get(r).copied().flatten().or_else(|| rows.get(r).and_then(|(_, v, g)| if *g { None } else { value_norm(v) }));
                        match cur {
                            None => done = true,
                            Some(cur) => {
                                if let Some((before, steps)) = c.last {
                                    let moved = cur - before;
                                    if steps != 0 && moved.abs() > 1e-4 { c.gain = (moved / steps as f32).abs().clamp(1e-4, 0.5); c.stall = 0; } else { c.stall += 1; }
                                }
                                let diff = c.target - cur;
                                if diff.abs() < 0.006 || c.stall >= 4 { done = true; } else {
                                    if c.row != selected as i32 { input.navigation_steps += c.row - selected as i32; }
                                    let mut steps = (diff / c.gain).round() as i32;
                                    if steps == 0 { steps = if diff > 0.0 { 1 } else { -1 }; }
                                    let steps = steps.clamp(-60, 60);
                                    input.knob2 += steps;
                                    c.last = Some((cur, steps));
                                }
                            }
                        }
                    }
                }
                if done { *sl = None; }
            }
            if let Some((target, row, delta)) = parameter_touch {
                if target == idx {
                    let (_, selected, _, _, _, _) = menu_window(app.as_mut(), wide_menu, visible_rows);
                    input.navigation_steps += row - selected as i32;
                    if delta != i32::MIN {
                        input.knob2 += delta;
                        input.knob1_press |= delta == 0 && row >= 0; // one tap selects and activates
                    }
                }
            }
            app.tick(&input);
            if play_idx == Some(idx) { push2_ui.performance_overlay(Some(app.grid_led_overlay())); }
            push2_ui.present(&app_name, Some(app.as_mut()));

            apply_scale_visual(&ui, app.slint_scale_info());
            let (rows, selected_in_window, more_above, more_below, m_top, m_total) = menu_window(app.as_mut(), wide_menu, visible_rows);
            let levels = app.slint_levels(visible_rows);
            let names: Vec<slint::SharedString> = rows.iter().map(|(n, _, _)| n.as_str().into()).collect();
            let values: Vec<slint::SharedString> = rows.iter().map(|(_, v, _)| v.as_str().into()).collect();
            let is_group: Vec<bool> = rows.iter().map(|(_, _, g)| *g).collect();
            let level_values: Vec<f32> = if levels.is_empty() {
                // The paged menu draws each value as a bar where the value
                // states its own scale (0..1, a percent, on/off); anything
                // else gets no bar rather than a guessed one.
                if wide_menu { rows.iter().map(|(_, v, g)| if *g { -1.0 } else { value_norm(v).unwrap_or(-1.0) }).collect() } else { vec![-1.0; rows.len()] }
            } else {
                levels.iter().map(|l| l.unwrap_or(-1.0)).collect()
            };
            // Keep row gesture targets alive across ordinary live value updates.
            if !model_matches(&ui.get_row_names(), &names) {
                ui.set_row_names(Rc::new(slint::VecModel::from(names)).into());
            }
            ui.set_row_values(Rc::new(slint::VecModel::from(values)).into());
            ui.set_row_is_group(Rc::new(slint::VecModel::from(is_group)).into());
            ui.set_row_levels(Rc::new(slint::VecModel::from(level_values)).into());
            ui.set_selected_row(selected_in_window as i32);
            ui.set_more_above(more_above);
            ui.set_more_below(more_below);
            ui.set_menu_top(m_top as i32);
            ui.set_menu_total(m_total as i32);
            ui.set_menu_visible(visible_rows as i32);
            ui.set_transport_label(match app.running() {
                Some(true) => "RUNNING".into(),
                Some(false) => "STOPPED".into(),
                None => slint::SharedString::from(""),
            });
            ui.set_grid_mode_label(app.grid_mode_label().unwrap_or("").into());
            ui.set_transport_action(app.transport_action().unwrap_or("").into());
            ui.set_hint_text(app.hint().into());
            ui.set_pad_lock_available(app.supports_pad_lock());

            // Real pad lighting: an app with its own meaning for the
            // pads (Sequencer's programmed/playhead steps) gets that;
            // any pad actually currently held lights up green as a
            // real "this note is sounding" indicator otherwise --
            // Plaits/Cascade/Voltage/Starlab all read `Input.grid` as
            // a keyboard, but until now nothing on this shared screen
            // ever reflected that back visually.
            // Read after this frame's tick, so the screen and the Push
            // show the pads as they are now, not a frame ago.
            let pad_overlay = if play_idx == Some(idx) { app.grid_led_overlay() } else { overlay.unwrap_or([led_output::PadColor::Off; 16]) };
            let pad_overlay = deck_for_timer.borrow().pad_lights().unwrap_or(pad_overlay);
            show_pads(&ui, &mut lights_for_timer.borrow_mut(), pad_lights::compose(pad_overlay, held_grid));
            // Plaits' bespoke visual (engine dots + real analyzer) --
            // every other app just gets `active_kind = 0` (the
            // generic full-width list).
            apply_play_column(&ui, app.play_column());
            let extra = app.slint_extra();
            let rove_dials: Option<Vec<(String, f32)>> = match &extra { app::SlintExtra::Rove(r) => Some(r.dials.iter().map(|d| (d.label.clone(), d.norm)).collect()), _ => None };
            apply_instrument_visual(&ui, extra);
            match rove_dials {
                Some(dials) => mod_sheet_frame(&ui, &mut mod_for_timer.borrow_mut(), &app_name, idx, &dials, &mut apps_ref, &modbus_for_mod, &mut gens_for_timer.borrow_mut()),
                None => { let mut m = mod_for_timer.borrow_mut(); if m.open { m.open = false; ui.set_mod_open(false); } }
            }
        }
    });

    ui.show().unwrap();
    println!("ROVE window shown; starting UI event loop");
    ui.run().unwrap();
}

fn bind_keyboard_selector(
    ui: &LiveHomeScreen,
    routing: Rc<RefCell<controller::performance::Routing>>,
    apps: Rc<RefCell<Vec<(String, Box<dyn app::App>)>>>,
    target_ids: Rc<RefCell<Vec<controller::performance::Target>>>,
    active: Rc<RefCell<Option<usize>>>,
) {
    let arm_routing = routing.clone(); let arm_apps = apps.clone();
    ui.on_midi_arm_clicked(move || arm_routing.borrow_mut().toggle(*active.borrow(), &arm_apps.borrow()));
    ui.on_keyboard_target_picked(move |index| {
        if index >= 0 {
            if let Some(target) = target_ids.borrow().get(index as usize).copied() {
                routing.borrow_mut().set_selection(target, &apps.borrow());
            }
        }
    });
}

/// Shows the pads on screen and sends the same colours to a connected
/// controller's LEDs (see pad_lights.rs), so the two always match.
fn show_pads(ui: &LiveHomeScreen, lights: &mut pad_lights::LightSync, pads: [led_output::PadColor; 16]) {
    let colors: Vec<slint::Color> = pads
        .iter()
        .map(|&c| {
            let (r, g, b) = pad_lights::rgb(c);
            slint::Color::from_rgb_u8(r, g, b)
        })
        .collect();
    ui.set_live_pad_colors(Rc::new(slint::VecModel::from(colors)).into());
    lights.update(pads);
}
