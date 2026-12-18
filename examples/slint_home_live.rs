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

// The simulator's modules come from the library (`src/lib.rs`); re-exported here so `crate::app::...` paths keep working.
pub use portamax_sim::{app, colour_sheet, arpeggiator, audio, clock, audio_bus, audio_devices, clouds_ffi, controller, controller_map, defaults, touch_range, trigger_buttons, gamepad_gilrs, display, led_output, pad_lights, manifest, midi_map, mixer_bus, modbus, studio_link, rig, contract, patch, patch_guide, patch_map, patch_home, instances, keyboard, paramlist, presets, plaits_ffi, flavour, synthesis, registry, spleen_fonts, startup_logo, theme, util, apps, note_bus, player_bus, midi_devices, io_cards, snap_input, launcher_styles};
#[cfg(target_os = "macos")]
pub use portamax_sim::gamepad;
pub use portamax_sim::run_inference;

#[path = "slint_common/live_midi.rs"]
mod live_midi;
#[path = "slint_common/gpu_lab.rs"]
mod gpu_lab;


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
        0 => HomeTileAction::Play,                          // Patch: the map of apps wired together
        1 => HomeTileAction::App("Keyboard"),
        2 => HomeTileAction::Role(app::SystemRole::Mixer),
        3 => HomeTileAction::App("Studio"),                 // Studio: the multitrack every app records into
        4 => HomeTileAction::App("Projects"),               // Projects: the SD card's projects folder
        5 => HomeTileAction::App("Files"),                  // Files: the SD card itself
        6 => HomeTileAction::List(0),                      // Apps: every app (the category slider still reaches CV Tools)
        _ => HomeTileAction::Role(app::SystemRole::Settings),
    }
}

/// The info line under the grid for the focused tile.
fn home_tile_hint(tile: usize, installed: usize) -> String {
    match tile {
        0 => format!("PATCH \u{B7} WIRE YOUR {installed} APPS TOGETHER"),
        1 => "KEYBOARD \u{B7} PLAY ANY APP, ARP, CHORDS, SCALES".into(),
        2 => "MIXER \u{B7} LEVELS FOR EVERY INSTRUMENT".into(),
        3 => "STUDIO \u{B7} RECORD ANY APP INTO EIGHT TRACKS".into(),
        4 => "PROJECTS \u{B7} SD CARD / PROJECTS".into(),
        5 => "FILES \u{B7} THE SD CARD".into(),
        6 => format!("APPS \u{B7} ALL {installed} APPS, BY SECTION"),
        _ => "SYSTEM \u{B7} SELECT: SETTINGS, FIRST ROW CONTROLS \u{B7} L1 + SELECT: CONTROLS".into(),
    }
}

// A window of an app's own, beside the device's (App::popout): its picture,
// with the keyboard forwarded to the app. O&C uses it, one per module.

/// Puts `v` into the model `cur` in place (rows that did not change keep their
/// widgets). A repeater whose model is REPLACED every frame is rebuilt every
/// frame, which destroys the touch target a mouse button is down on: a click
/// held for longer than one frame (any human click) then never completes.
/// Returns false when `cur` is not a `VecModel` yet and has to be replaced.
fn refresh_model<T: Clone + PartialEq + 'static>(cur: &slint::ModelRc<T>, v: &[T]) -> bool {
    use slint::Model;
    let Some(vm) = cur.as_any().downcast_ref::<slint::VecModel<T>>() else { return false };
    let old = vm.row_count();
    for (i, x) in v.iter().enumerate().take(old) {
        if vm.row_data(i).as_ref() != Some(x) { vm.set_row_data(i, x.clone()); }
    }
    for x in v.iter().skip(old) { vm.push(x.clone()); }
    for i in (v.len()..old).rev() { vm.remove(i); }
    true
}

macro_rules! set_model {
    ($ui:expr, $get:ident, $set:ident, $v:expr) => {{
        let v = $v;
        if !refresh_model(&$ui.$get(), &v) { $ui.$set(Rc::new(slint::VecModel::from(v)).into()); }
    }};
}

#[path = "slint_common/home_ui.rs"]
mod ui;
pub use ui::*;

/// Which boot stage is currently showing -- see `startup_logo.rs`.
/// Own copy of `os.rs`'s `SplashStage` (that one's private to `Os`,
/// and this example doesn't otherwise depend on `os.rs` at all).
#[derive(Clone, Copy, PartialEq)]
#[allow(dead_code)]
enum SplashStage {
    Szyk,
    Rove,
}

/// The boot timeline, in seconds since start: black, SZYK fades in, holds, fades out, black, ROVE fades in, holds,
/// fades out, black, then the menu fades up from black. Returns (logo 0 none / 1 SZYK / 2 ROVE, logo alpha,
/// black cover alpha, finished).
fn boot_phase(e: f32) -> (u8, f32, f32, bool) {
    // (duration, kind 0 black / 1 in / 2 hold / 3 out / 4 menu, logo)
    const T: [(f32, u8, u8); 10] = [(0.5, 0, 0), (0.9, 1, 1), (1.1, 2, 1), (0.8, 3, 1), (0.45, 0, 0), (0.9, 1, 2), (1.1, 2, 2), (0.8, 3, 2), (0.3, 0, 0), (1.0, 4, 0)];
    let ease = |u: f32| u * u * (3.0 - 2.0 * u);
    let mut acc = 0.0;
    for (d, kind, logo) in T {
        if e < acc + d {
            let u = ease(((e - acc) / d).clamp(0.0, 1.0));
            return match kind {
                1 => (logo, u, 1.0, false),
                2 => (logo, 1.0, 1.0, false),
                3 => (logo, 1.0 - u, 1.0, false),
                4 => (0, 0.0, 1.0 - u, false),
                _ => (0, 0.0, 1.0, false),
            };
        }
        acc += d;
    }
    (0, 0.0, 0.0, true)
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
    // A flavoured app (src/flavour/) carries its own palette: the chrome and every part of its screen follow it.
    if let Some(d) = flavour::lookup_by_name(name) {
        return Some((c(d.bg), c(d.ink), c(theme::accent_for(name, d.accent)), c(d.dim)));
    }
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
#[path = "slint_common/style_host.rs"]
mod style_host;
#[path = "slint_common/recorder.rs"]
mod recorder;

/// The launcher picture of an app (its manifest's `icon`), decoded once and kept: the PNG next to the
/// SVG when there is one (`AppManifest::icon_file`), else the SVG itself, which Slint parses once.
fn launcher_icon(name: &str) -> Option<slint::Image> {
    thread_local! { static CACHE: RefCell<std::collections::HashMap<String, Option<slint::Image>>> = RefCell::new(Default::default()); }
    CACHE.with(|c| c.borrow_mut().entry(name.to_string()).or_insert_with(|| {
        let file = launcher::icon_file(name);
        file.and_then(|f| slint::Image::load_from_path(&f).ok())
    }).clone())
}

/// The preview screenshot of an app (400x240, see `AppManifest::preview_file`), decoded on first selection and kept,
/// so scrolling the list only ever swaps a cached image.
fn launcher_preview(name: &str) -> Option<slint::Image> {
    thread_local! { static CACHE: RefCell<std::collections::HashMap<String, Option<slint::Image>>> = RefCell::new(Default::default()); }
    CACHE.with(|c| c.borrow_mut().entry(name.to_string()).or_insert_with(|| {
        launcher::preview_file(name).and_then(|f| slint::Image::load_from_path(&f).ok())
    }).clone())
}

/// The picture of a Studio cell painted with `Paint.k == 5` (the id of an app's icon, see
/// `apps::studio::device::picture_id`); an empty image for every other cell.
fn daw_picture(p: app::Paint) -> slint::Image {
    if p.k != 5 {
        return slint::Image::default();
    }
    thread_local! { static CACHE: RefCell<std::collections::HashMap<u32, slint::Image>> = RefCell::new(Default::default()); }
    CACHE.with(|c| c.borrow_mut().entry(p.rgb).or_insert_with(|| apps::studio::device::picture_path(p.rgb).and_then(|f| slint::Image::load_from_path(&f).ok()).unwrap_or_default()).clone())
}

/// Hands the launcher the pictures of the rows on screen and of the selected app. Call it when the
/// visible rows or the selection change, not every frame.
fn set_launcher_icons(ui: &LiveHomeScreen, selected: &str) {
    let shot = if selected.is_empty() { None } else { launcher_preview(selected) };
    ui.set_home_preview_ok(shot.is_some());
    ui.set_home_preview(shot.unwrap_or_default());
    ui.set_home_preview_accent(app_palette(selected).map_or(slint::Color::from_rgb_u8(0xFF,0xDA,0x8A), |p| p.2));
    let detail = if selected.is_empty() { None } else { launcher_icon(selected) };
    ui.set_home_icon_ok(detail.is_some());
    ui.set_home_icon(detail.unwrap_or_default());
}

fn apply_scale_visual(ui: &LiveHomeScreen, info: Option<app::music_scales::ScaleInfo>) {
    ui.set_scale_visible(info.is_some());
    if let Some(info)=info {
        ui.set_scale_name(info.name.into()); ui.set_scale_root(info.root.into());ui.set_scale_notes(info.notes.into());
        set_model!(ui, get_scale_keys, set_scale_keys, info.keys);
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
        portamax_sim::util::saves_dir().join("deck.json")
    }
    fn load() -> Deck {
        // A device that has never had anything pinned starts with eight apps that make music from the
        // first touch, with nothing to set up.
        const STARTERS: [&str; 8] = ["Chordsmith", "Theremin", "Conductor", "Mouth Drums", "Monsoon", "Kepler", "Analog Drums", "Looper"];
        let mut pinned: Vec<Option<String>> = STARTERS.iter().map(|s| Some(s.to_string())).collect();
        if let Ok(text) = std::fs::read_to_string(Self::path()) {
            if let Ok(v) = serde_json::from_str::<Vec<Option<String>>>(&text) {
                pinned = vec![None; 8];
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

/// Where the rows `window` (what a narrow side list shows) start in the whole list `all`: at `hint` when the
/// rows there are the same, else the first place whose names and groups match. None when the window is not a
/// stretch of the list (an app that shows other rows than it lists), so no bar is guessed for it.
fn window_start(all: &[(String, String, bool)], window: &[(String, String, bool)], hint: usize) -> Option<usize> {
    if window.is_empty() { return Some(0); }
    let same = |at: usize, values: bool| at + window.len() <= all.len() && window.iter().zip(&all[at..]).all(|(w, a)| w.0 == a.0 && w.2 == a.2 && (!values || w.1 == a.1));
    for values in [true, false] {
        if same(hint, values) { return Some(hint); }
        if let Some(at) = (0..=all.len().saturating_sub(window.len())).find(|&at| same(at, values)) { return Some(at); }
    }
    None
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
struct Slide { idx: usize, row: i32, ctl: paramlist::SlideCtl }

/// Models are replaced only when their content changed: rebuilding a list every tick destroys the tile under the finger between press and release, so a tap never lands.
fn changed(key: &'static str, v: &Vec<String>) -> bool {
    thread_local!{ static SEEN: std::cell::RefCell<std::collections::HashMap<&'static str, Vec<String>>> = Default::default(); }
    SEEN.with(|m| { let mut m = m.borrow_mut(); if m.get(key) == Some(v) { false } else { m.insert(key, v.clone()); true } })
}

/// Where Play is: Home's PATCH tile opens the Patch map directly.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlayView { Off, Map }

struct Play {
    view: PlayView,
    roles: rig::Roles,
    /// The app was opened from the Patch map: F1 goes back to it.
    in_rig: bool,
}

#[path = "slint_home_live/map.rs"]
mod map;
pub(crate) use map::*;

#[path = "slint_home_live/modsheet.rs"]
mod modsheet;
pub(crate) use modsheet::*;

#[path = "slint_home_live/presets_ui.rs"]
mod presets_ui;
pub(crate) use presets_ui::*;

#[path = "slint_home_live/assign_ui.rs"]
mod assign_ui;
pub(crate) use assign_ui::*;
#[path = "slint_home_live/colour_ui.rs"]
mod colour_ui;
pub(crate) use colour_ui::*;

#[path = "slint_home_live/dials.rs"]
mod dials;
pub(crate) use dials::*;

#[path = "slint_home_live/rove_graph.rs"]
mod rove_graph;
pub(crate) use rove_graph::*;
include!("slint_common/flavour_glue.rs");

#[path = "slint_home_live/visuals.rs"]
mod visuals;
pub(crate) use visuals::*;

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
#[path = "slint_home_live/states.rs"]
mod states;
pub(crate) use states::*;

#[path = "slint_common/chop_preview.rs"]
mod chop_preview;
#[path = "slint_common/map_stress.rs"]
mod map_stress;
#[path = "slint_common/guide_shot.rs"]
mod guide_shot;

fn main() {
    patch::legacy_names::migrate_default();
    let args: Vec<String> = std::env::args().collect();
    use portamax_sim::target_profile::{TargetProfile,ViewMode};
    let target_profile=TargetProfile::bb();
    let gpu_lab_start=args.iter().any(|a|a=="--gpu-lab");
    let view_mode=ViewMode::from_args(&args).unwrap_or_else(|e|{eprintln!("{e}");std::process::exit(2)})
        .or_else(|| (gpu_lab_start || args.len() == 1).then_some(ViewMode::PixelPerfect));
    let rk3588=view_mode.is_some();
    let rk3588_panel=view_mode.is_some_and(ViewMode::panel);
    if let Some(scale)=view_mode.and_then(|m|m.scale(&target_profile)) {
        std::env::set_var("SLINT_SCALE_FACTOR",scale.to_string());
    }
    if args.iter().any(|a| a == "--target-specs") || rk3588 {
        println!("DESIGN TARGET: {}",target_profile.summary());
        println!("HOST (actual): {}",TargetProfile::host_label());
        println!("Frame target {:.2} ms | Audio target {:.2} ms | not SoC emulation",target_profile.frame_budget_ms(),target_profile.audio_budget_ms());
    }
    if args.iter().any(|a| a == "--target-specs") {return;}
    if args.iter().any(|a| a == "--rk3588-list") {
        let catalog = manifest::discover(std::path::Path::new(APPS_DIR));
        for m in &catalog { println!("{}\t{}\t{}", m.id, m.name, m.category); }
        println!("{} built-in manifests", catalog.len());
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-chop") {
        chop_preview::render(args.get(2).expect("usage: --render-chop OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-patch-guide") {
        guide_shot::render(args.get(2).expect("usage: --render-patch-guide OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-map-stress") {
        map_stress::render(args.get(2).expect("usage: --render-map-stress OUTPUT_DIRECTORY"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--render-1080p") {
        display_preview::render_1080p(args.get(2).expect("usage: --render-1080p OUTPUT_DIRECTORY"));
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
    if args.get(1).map(String::as_str) == Some("--record-turing") {
        showcase::record_turing(args.get(2).expect("usage: --record-turing OUTPUT_DIRECTORY"));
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
    // Offline render commands have returned above. Native GPU mode uses
    // Slint's shared WGPU30 device; legacy and explicit software mode remain available.
    let use_gpu=(rk3588 || args.iter().any(|a|a=="--gpu")) && !args.iter().any(|a|a=="--software");
    if use_gpu {
        if std::env::var_os("SLINT_BACKEND").is_none() {
            std::env::set_var("SLINT_BACKEND","winit-femtovg-wgpu");
        }
        slint::BackendSelector::new()
            .require_wgpu_30(slint::wgpu_30::WGPUConfiguration::default())
            .select().unwrap_or_else(|e|panic!("GPU initialization failed: {e}; use --software to debug UI"));
    } else if args.iter().any(|a|a=="--software") {
        std::env::set_var("SLINT_BACKEND","winit-software");
    }
    let cutoff = Arc::new(AtomicF32::new(1000.0));
    let sensitivity = Arc::new(AtomicF32::new(0.1));
    let nav_speed = Arc::new(AtomicF32::new(3.0));
    let show_cpu = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let midi_map = Arc::new(midi_map::MidiMap::new());
    let accent = Arc::new(theme::ThemeColor::new(theme::ACCENT_DEFAULT_HUE, theme::ACCENT_DEFAULT_SAT, theme::ACCENT_DEFAULT_VAL));
    let background = Arc::new(theme::ThemeColor::new(theme::BG_DEFAULT_HUE, theme::BG_DEFAULT_SAT, theme::BG_DEFAULT_VAL));
    // What the owner chose last time (accent, background, the apps' own colours); nothing saved, nothing changes.
    theme::load_from(&theme::path(), &accent, &background);
    let theme_persist = Rc::new(RefCell::new(theme::Persist::new(&accent, &background)));
    let master_volume = Arc::new(AtomicF32::new(1.0));
    let modbus = Arc::new(ModBus::new());
    let audio_bus = Arc::new(AudioBus::new());
    let mixer_bus = Arc::new(MixerBus::new());

    let engine = audio::new_engine(Arc::clone(&master_volume));
    let (mut audio_host, device_state) = AudioHost::open_resilient(Arc::clone(&engine));
    println!("Live Home prototype -- output device: {}", device_state.current_output());
    let device_state = Arc::new(device_state);


    let sd_apps = manifest::sd_apps_dir();
    // Generated cartridges must also be available on the current RK3588 display profile.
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
        Arc::clone(&show_cpu),
        Arc::clone(&midi_map),
        Arc::clone(&accent),
        Arc::clone(&background),
        Arc::clone(&note_bus),
    );
    context.provide(Arc::clone(&io_cards));
    // The Pads node reads the player's hands from here; the timer publishes them.
    let player_bus = context.get::<player_bus::PlayerBus>();
    let registry = Rc::new(Registry::new(context));
    launcher::install_catalog(manifests.iter().filter(|m| registry.implements(m)).map(|m| (m.name.clone(), m.category.clone(), m.launcher_description())));
    launcher::install_icons(manifests.iter().map(|m| (m.name.clone(), m.icon_file())));
    launcher::install_previews(manifests.iter().map(|m| (m.name.clone(), m.preview_file())));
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

    let instance_host = Rc::new(RefCell::new(instances::Host::new(Rc::clone(&registry), Arc::clone(&engine), manifests.iter().filter(|m| registry.implements(m)).cloned().collect())));
    let apps = Rc::new(RefCell::new(apps));
    // Windows of apps' own, by app index (see PopoutWindow).
    let popouts: Rc<RefCell<std::collections::HashMap<usize, PopoutWindow>>> = Rc::default();
    // `None` = the home/launcher list; `Some(i)` = that app is active.
    let active: Rc<RefCell<Option<usize>>> = Rc::new(RefCell::new(None));
    let routing = Rc::new(RefCell::new(controller::performance::Routing::default()));
    let target_ids: Rc<RefCell<Vec<controller::performance::Target>>> = Rc::new(RefCell::new(Vec::new()));
    let home_list = Rc::new(RefCell::new(ParamList::new()));
    let launcher = Rc::new(RefCell::new(launcher::Launcher::default()));
    // The first-run tour (shown once over the home screen; the TOUR button replays it) and the taps that drive it.
    let tour = Rc::new(RefCell::new(launcher::tour::Tour::first_run(launcher::tour::flag_path())));
    // Home's two levels: the tile grid (true) and the launcher list behind it.
    let home_tiles = Rc::new(std::cell::Cell::new(true));
    let play = Rc::new(RefCell::new(Play::new(manifests.clone())));
    let mod_sheet = Rc::new(RefCell::new(ModSheet::new()));
    let wiring = rig::Wiring { notes: Arc::clone(&note_bus), audio: Arc::clone(&audio_bus), mixer: Arc::clone(&mixer_bus), modbus: Arc::clone(&modbus) };
    let home_tile = Rc::new(std::cell::Cell::new(0usize));
    let tile_pick: Rc<std::cell::Cell<Option<usize>>> = Rc::new(std::cell::Cell::new(None));


    println!("App registry ready; creating Slint window");
    let ui = LiveHomeScreen::new().unwrap();
    ui.set_rk3588_mode(rk3588);
    ui.set_rk3588_screen_only(rk3588_panel);
    ui.set_gpu_lab_target(format!("{} / {} / {} GiB {}",target_profile.soc,target_profile.gpu,target_profile.ram_gib,target_profile.ram_type).into());
    ui.set_gpu_lab_host(TargetProfile::host_label().into());
    if use_gpu {gpu_lab::attach(&ui,target_profile.clone());}
    else {ui.set_gpu_lab_stats("GPU disabled — launch with --gpu or a new view mode (without --software)".into());}
    if rk3588 {
        println!("RK3588S2 compatibility preview: {} implemented built-in apps", apps.borrow().len());
    }
    launcher_styles::load();
    let style_host = Rc::new(RefCell::new(style_host::StyleHost::new(&ui, &apps.borrow().iter().map(|(n, _)| n.clone()).collect::<Vec<_>>())));
    let preset_ui = Rc::new(RefCell::new(PresetUi::new()));
    { let p = Rc::clone(&preset_ui); ui.on_preset_row(move |i| p.borrow_mut().pending.push(PresetEv::Row(i.max(0) as usize))); }
    { let p = Rc::clone(&preset_ui); ui.on_preset_star(move |i| p.borrow_mut().pending.push(PresetEv::Star(i.max(0) as usize))); }
    { let p = Rc::clone(&preset_ui); ui.on_preset_chip(move |i| p.borrow_mut().pending.push(PresetEv::Chip(i.max(0) as usize))); }
    { let p = Rc::clone(&preset_ui); ui.on_preset_btn(move |i| p.borrow_mut().pending.push(PresetEv::Btn(i))); }
    // The ASSIGN sheet: every tap becomes an event the next frame turns into one command for the app's router.
    // The COLOUR sheet (src/colour_sheet.rs, docs/THEME.md): every tap becomes an event the next frame applies.
    let colour_ui = Rc::new(RefCell::new(ColourUi::new()));
    { let c = Rc::clone(&colour_ui); ui.on_colour_follow(move || c.borrow_mut().pending.push(colour_sheet::Ev::Follow)); }
    { let c = Rc::clone(&colour_ui); ui.on_colour_pick(move |i| c.borrow_mut().pending.push(colour_sheet::Ev::Swatch(i.max(0) as usize))); }
    { let c = Rc::clone(&colour_ui); ui.on_colour_hue_set(move |f| c.borrow_mut().pending.push(colour_sheet::Ev::Hue(f))); }
    { let c = Rc::clone(&colour_ui); ui.on_colour_bright_set(move |f| c.borrow_mut().pending.push(colour_sheet::Ev::Bright(f))); }
    { let c = Rc::clone(&colour_ui); ui.on_colour_close(move || c.borrow_mut().pending.push(colour_sheet::Ev::Close)); }
    let assign_ui = Rc::new(RefCell::new(AssignUi::new()));
    { let a = Rc::clone(&assign_ui); ui.on_assign_src(move |i| a.borrow_mut().pending.push(AsgEv::Src(i.max(0) as usize))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_slot(move |i| a.borrow_mut().pending.push(AsgEv::Slot(i.max(0) as usize))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_pick_open(move |i| a.borrow_mut().pending.push(AsgEv::PickOpen(i.max(0) as usize))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_pick(move |i| a.borrow_mut().pending.push(AsgEv::Pick(i.max(0) as usize))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_amount(move |i, p| a.borrow_mut().pending.push(AsgEv::Amount(i.max(0) as usize, p))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_step(move |i, d| a.borrow_mut().pending.push(AsgEv::Step(i.max(0) as usize, d))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_curve(move |i| a.borrow_mut().pending.push(AsgEv::Curve(i.max(0) as usize))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_mode(move |i| a.borrow_mut().pending.push(AsgEv::Mode(i.max(0) as usize))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_learn(move |i| a.borrow_mut().pending.push(AsgEv::Learn(i.max(0) as usize))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_remove(move |i| a.borrow_mut().pending.push(AsgEv::Remove(i.max(0) as usize))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_btn(move |i| a.borrow_mut().pending.push(AsgEv::Btn(i))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_meter(move |v, down| a.borrow_mut().pending.push(AsgEv::Meter(v, down))); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_cancel(move || a.borrow_mut().pending.push(AsgEv::Cancel)); }
    { let a = Rc::clone(&assign_ui); ui.on_assign_chip(move || { let mut a = a.borrow_mut(); let open = a.open; a.pending.push(if open { AsgEv::Close } else { AsgEv::Open }); }); }
    {
        let names: Vec<slint::SharedString> = apps.borrow().iter().map(|(n, _)| n.as_str().into()).collect();
        set_model!(ui, get_home_names, set_home_names, names);
    }

    // Boot sequence: SZYK -> ROVE, each up for 2s or until any input,
    // then the launcher takes over -- same behavior/duration as the
    // real device's `Os::run` (see os.rs's own `SPLASH_DURATION`/
    // `SplashStage`), just driven from this timer loop instead.
    const SPLASH_DURATION: std::time::Duration = std::time::Duration::from_secs(2);
    let app_maker_start = args.iter().any(|a| a == "--app-maker");
    if gpu_lab_start || app_maker_start {
        let start_name = if app_maker_start { "App Maker" } else { "Prism 3D" };
        let mut list=apps.borrow_mut();
        if let Some(i)=list.iter().position(|(name,_)|name==start_name) {
            list[i].1.on_enter();
            *active.borrow_mut()=Some(i);
            launcher.borrow_mut().visit(i);
            ui.set_active_app_name(start_name.into());
            ui.set_on_home(false);
        }
        ui.set_splash_active(false);
        ui.set_splash_fading(false);
    }
    let splash_stage: Rc<RefCell<Option<SplashStage>>> = Rc::new(RefCell::new(if gpu_lab_start || app_maker_start {None}else{Some(SplashStage::Szyk)}));
    let splash_deadline: Rc<RefCell<std::time::Instant>> = Rc::new(RefCell::new(std::time::Instant::now())); // the instant the boot began
    ui.set_splash_active(!(gpu_lab_start || app_maker_start));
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
    let apps_for_milk = Rc::clone(&apps);
    let active_for_milk = Rc::clone(&active);
    ui.on_milk_action(move |cmd,value| {
        if let Some(idx)=*active_for_milk.borrow(){
            let mut list=apps_for_milk.borrow_mut();
            if list[idx].0=="MILK"{list[idx].1.slint_pointer_pick(cmd as f32,value);}
        }
    });
    let apps_for_liquid=Rc::clone(&apps);
    let active_for_liquid=Rc::clone(&active);
    ui.on_liquid_action(move |cmd,value|{
        if let Some(idx)=*active_for_liquid.borrow(){
            let mut list=apps_for_liquid.borrow_mut();
            if list[idx].0=="LIQUID LIGHT"{list[idx].1.slint_pointer_pick(cmd as f32,value);}
        }
    });
    let apps_for_drip=Rc::clone(&apps);
    let active_for_drip=Rc::clone(&active);
    ui.on_liquid_drip(move |x,y|{
        if let Some(idx)=*active_for_drip.borrow(){
            let mut list=apps_for_drip.borrow_mut();
            if list[idx].0=="LIQUID LIGHT"{list[idx].1.slint_pointer_pick(x,y);}
        }
    });
    // DJ uses the same direct native command path as the visual panels.
    let apps_for_dj=Rc::clone(&apps);
    let active_for_dj=Rc::clone(&active);
    ui.on_dj_action(move |cmd,value|{
        if let Some(idx)=*active_for_dj.borrow(){
            let mut list=apps_for_dj.borrow_mut();
            if list[idx].0=="DJ"{list[idx].1.slint_pointer_pick(cmd as f32,value);}
        }
    });
    let host_return:Rc<std::cell::Cell<Option<usize>>>=Rc::new(std::cell::Cell::new(None));
    let host_return_pressed=Rc::new(std::cell::Cell::new(false));
    {let p=Rc::clone(&host_return_pressed);ui.on_host_return(move||p.set(true));}
    let apps_for_busker=Rc::clone(&apps);
    let active_for_busker=Rc::clone(&active);
    ui.on_busker_action(move |cmd,value|{
        if let Some(idx)=*active_for_busker.borrow(){
            let mut list=apps_for_busker.borrow_mut();
            if list[idx].0=="Busker"{list[idx].1.slint_pointer_pick(cmd as f32,value);}
        }
    });
    let liquid_window=ui.as_weak();
    ui.on_liquid_rotate(move |portrait|{
        if let Some(ui)=liquid_window.upgrade(){
            if ui.get_rk3588_screen_only(){
                let scale=ui.window().scale_factor();
                let (w,h)=if portrait{(540.0_f32,960.0_f32)}else{(960.0_f32,540.0_f32)};
                ui.window().set_size(slint::PhysicalSize::new((w*scale).round() as u32,(h*scale).round() as u32));
            }
        }
    });
    let dj_window=ui.as_weak();
    ui.on_dj_rotate(move |portrait|{
        if let Some(ui)=dj_window.upgrade(){
            if ui.get_rk3588_screen_only(){
                let scale=ui.window().scale_factor();
                let (w,h)=if portrait{(540.0_f32,960.0_f32)}else{(960.0_f32,540.0_f32)};
                ui.window().set_size(slint::PhysicalSize::new((w*scale).round() as u32,(h*scale).round() as u32));
            }
        }
    });
    let busker_rotate_window=ui.as_weak();
    ui.on_busker_rotate(move |portrait|{
        if let Some(ui)=busker_rotate_window.upgrade(){
            if ui.get_rk3588_screen_only(){
                let scale=ui.window().scale_factor();
                let (w,h)=if portrait{(540.0_f32,960.0_f32)}else{(960.0_f32,540.0_f32)};
                ui.window().set_size(slint::PhysicalSize::new((w*scale).round() as u32,(h*scale).round() as u32));
            }
        }
    });
    let apps_for_psyche=Rc::clone(&apps);
    let active_for_psyche=Rc::clone(&active);
    ui.on_psyche_action(move |cmd,value|{
        if let Some(idx)=*active_for_psyche.borrow(){let mut list=apps_for_psyche.borrow_mut();if list[idx].0=="PSYCHE"{list[idx].1.slint_pointer_pick(cmd as f32,value);}}
    });
    let apps_for_psyche_touch=Rc::clone(&apps);
    let active_for_psyche_touch=Rc::clone(&active);
    ui.on_psyche_touch(move |x,y|{
        if let Some(idx)=*active_for_psyche_touch.borrow(){let mut list=apps_for_psyche_touch.borrow_mut();if list[idx].0=="PSYCHE"{list[idx].1.slint_pointer_pick(100.0+x,y);}}
    });
    let psyche_window=ui.as_weak();
    ui.on_psyche_rotate(move |portrait|{
        if let Some(ui)=psyche_window.upgrade(){
            if ui.get_rk3588_screen_only(){
                let scale=ui.window().scale_factor();
                let (w,h)=if portrait{(540.0_f32,960.0_f32)}else{(960.0_f32,540.0_f32)};
                ui.window().set_size(slint::PhysicalSize::new((w*scale).round() as u32,(h*scale).round() as u32));
            }
        }
    });
    // Merge touch menu edits into the normal frame so held pads/MIDI remain intact.
    // A touch names a row of the WHOLE list (`RowTouch`), by the window the screen showed when the finger
    // went down; touches before the next frame are merged instead of the last one winning.
    let pending_parameter = Rc::new(RefCell::new(None::<(usize, paramlist::RowTouch)>));
    // Double tap on a menu row (or on a dial of a flavoured menu, `defaults::DIAL_RESET`): (app, row) to put back to default.
    let pending_reset = Rc::new(RefCell::new(None::<(usize, usize)>));
    let row_tap = Rc::new(RefCell::new(defaults::DoubleTap::default()));
    let shown_top = Rc::new(std::cell::Cell::new(0i32));
    let parameter_for_callback = Rc::clone(&pending_parameter);
    let active_for_parameters = Rc::clone(&active);
    let top_for_callback = Rc::clone(&shown_top);
    let reset_for_callback = Rc::clone(&pending_reset);
    let tap_for_callback = Rc::clone(&row_tap);
    ui.on_parameter_touched(move |row, delta| {
        if let Some(idx) = *active_for_parameters.borrow() {
            let at = (top_for_callback.get() + row).max(0) as usize;
            if delta == defaults::DIAL_RESET {
                // A double tap the Slint side already recognised (a row body, or a dial in a flavoured menu).
                *reset_for_callback.borrow_mut() = Some((idx, at));
                tap_for_callback.borrow_mut().clear();
                return;
            }
            if row >= 0 && delta == 0 {
                if tap_for_callback.borrow_mut().tap(((idx as u64) << 32) | at as u64, 0.0, 0.0, std::time::Instant::now()) { *reset_for_callback.borrow_mut() = Some((idx, at)); }
            } else { tap_for_callback.borrow_mut().clear(); }
            let touch = paramlist::RowTouch::on_screen(top_for_callback.get(), row, delta);
            let mut slot = parameter_for_callback.borrow_mut();
            let prev = slot.filter(|(i, _)| *i == idx).map(|(_, t)| t);
            *slot = Some((idx, paramlist::RowTouch::merge(prev, touch)));
        }
    });
    // A touch on the mixer board, handed to the app through its Input.
    let pending_board: Rc<RefCell<Option<(usize, (i32, i32, i32))>>> = Rc::new(RefCell::new(None));
    let board_for_callback = Rc::clone(&pending_board);
    let active_for_board = Rc::clone(&active);
    // A tap on the Controller app's device diagram (Controls page): same hand-off as the Mixer
    // board, tagged 0x434C so the app can tell it apart (apps::controller_setup::CTL_TOUCH).
    {
        let board = Rc::clone(&pending_board);
        let active_for_ctl = Rc::clone(&active);
        ui.on_ctl_touched(move |i| {
            if let Some(idx) = *active_for_ctl.borrow() { *board.borrow_mut() = Some((idx, (i, 0x434C, 0))); }
        });
    }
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
            *parameter_for_scroll.borrow_mut() = Some((idx, paramlist::RowTouch::select(target)));
        }
    });
    // A touch on a slider row: the value follows the finger (left edge 0, right edge 100).
    let slide: Rc<RefCell<Option<Slide>>> = Rc::new(RefCell::new(None));
    let slide_for_cb = Rc::clone(&slide);
    let active_for_slide = active.clone();
    let top_for_slide = Rc::clone(&shown_top);
    ui.on_menu_slid(move |row, f| {
        if let Some(idx) = *active_for_slide.borrow() {
            let row = row + top_for_slide.get();
            let mut s = slide_for_cb.borrow_mut();
            match s.as_mut() {
                Some(c) if c.idx == idx && c.row == row => c.ctl.retarget(f),
                _ => *s = Some(Slide { idx, row, ctl: paramlist::SlideCtl::new(f) }),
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
            *parameter_for_page.borrow_mut() = Some((idx, paramlist::RowTouch::select(target)));
        }
    });
    // Clicks on a full-screen app's picture (the Grid app's keys).
    let apps_for_dial=apps.clone();let active_for_dial=active.clone();
    ui.on_play_dial_edited(move |dial,delta| {
        if let Some(idx)=*active_for_dial.borrow() {
            if delta==defaults::DIAL_RESET { DIAL_DRAG.with(|d| d.borrow_mut().clear()); reset_play_dial(apps_for_dial.borrow_mut()[idx].1.as_mut(),dial); }
            else if delta==defaults::DIAL_FOCUS { focus_play_dial(apps_for_dial.borrow_mut()[idx].1.as_mut(),dial); }
            else { drag_play_dial(apps_for_dial.borrow_mut()[idx].1.as_mut(),dial,delta); }
        }
    });
    let apps_for_library=Rc::clone(&apps);let active_for_library=Rc::clone(&active);
    ui.on_library_search(move |query| {if let Some(idx)=*active_for_library.borrow(){apps_for_library.borrow_mut()[idx].1.slint_library_search(query.as_str());}});
    // The wide canvas (src/ui_kit/pan.rs, docs/WIDE_CANVAS.md): one pan per wide app, for the session.
    let wide = Rc::new(RefCell::new(portamax_sim::ui_kit::pan::WideShell::new()));
    let wide_for_screen = Rc::clone(&wide);
    let apps_for_screen = Rc::clone(&apps);
    let active_for_screen = Rc::clone(&active);
    ui.on_screen_touched(move |x, y| {
        if let Some(idx) = *active_for_screen.borrow() {
            let mut apps = apps_for_screen.borrow_mut();
            let (name, app) = &mut apps[idx];
            if app.wide().is_some() {
                wide_for_screen.borrow_mut().pointer(app.as_mut(), name.as_str(), x, y);
            } else {
                app.slint_pointer_pick(x, y);
            }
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
    }
    {
        let m = Rc::clone(&mod_sheet); ui.on_rove_dial_held(move |i| m.borrow_mut().pending.push(ModEvent::Held(i.max(0) as usize)));
        let m = Rc::clone(&mod_sheet); ui.on_mod_row_picked(move |i| m.borrow_mut().pending.push(ModEvent::Row(i.max(0) as usize)));
        let m = Rc::clone(&mod_sheet); ui.on_mod_row_edited(move |i, d| m.borrow_mut().pending.push(ModEvent::Edit(i.max(0) as usize, d)));
        let m = Rc::clone(&mod_sheet); ui.on_mod_remove(move || m.borrow_mut().pending.push(ModEvent::Remove));
        let m = Rc::clone(&mod_sheet); ui.on_mod_close(move || m.borrow_mut().pending.push(ModEvent::Close));
        let m = Rc::clone(&mod_sheet); ui.on_mod_next(move || m.borrow_mut().pending.push(ModEvent::Next));
    }
    { let t = home_tile.clone(); ui.on_home_tile_focused(move |i| t.set((i.max(0) as usize).min(HOME_TILES - 1))); }
    { let t = home_tile.clone(); let p = tile_pick.clone(); ui.on_home_tile_picked(move |i| { let i = (i.max(0) as usize).min(HOME_TILES - 1); t.set(i); p.set(Some(i)); }); }
    ui.on_home_category_picked(move |i|{let mut l=launcher_for_category.borrow_mut();l.category=(i as usize).min(launcher::RECENT);l.query.clear();list_for_category.borrow_mut().selected=0;});
    { let t = tour.clone(); ui.on_tour_act(move |i| t.borrow_mut().act(match i { 0 => launcher::tour::Act::Skip, 1 => launcher::tour::Act::Back, _ => launcher::tour::Act::Next })); }
    { let t = tour.clone(); ui.on_home_tour(move || t.borrow_mut().replay()); }
    { let l = launcher.clone(); let list = home_list.clone(); ui.on_home_find_key(move |k| { if l.borrow_mut().edit_query(k.as_str()) { list.borrow_mut().selected = 0; } }); }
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
    portamax_sim::song_key::load();
    let deck = Rc::new(RefCell::new(Deck::load()));
    let deck_for_down = Rc::clone(&deck);
    // Hold MIXER (the fourth key) in any app: 0.5 s = STOP this app, 1.5 s = PANIC (every app, every transport).
    // The Mixer, Settings and Home have no sound of their own, so there it is PANIC at once. One gesture, everywhere.
    #[derive(Default)]
    struct StopHold { down_at: Option<std::time::Instant>, last_hold: Option<std::time::Duration>, skip_up: bool }
    let stop_hold = Rc::new(RefCell::new(StopHold::default()));
    // The TRIGGER / GATE button on a free F key (`trigger_buttons.rs`): hold = gate, tap (or the key) = trigger.
    let trigger = Rc::new(RefCell::new(trigger_buttons::TriggerButton::default()));
    let trig_slot: Rc<std::cell::Cell<Option<usize>>> = Rc::new(std::cell::Cell::new(None));
    let trig_down_seen = Rc::new(std::cell::Cell::new(false));
    let sound = audio_bus.sound();
    let sound_for_f = sound.clone();
    let stop_hold_for_down = Rc::clone(&stop_hold);
    let (trigger_for_down, slot_for_down, seen_for_down) = (Rc::clone(&trigger), Rc::clone(&trig_slot), Rc::clone(&trig_down_seen));
    let preset_for_down = Rc::clone(&preset_ui);
    ui.on_f_down(move |i, down| {
        if std::env::var("PLAY_TRACE").is_ok() { eprintln!("cb f_down {i} {down}"); }
        if i == 1 {
            let mut pu = preset_for_down.borrow_mut();
            if down { pu.f2_down = Some(std::time::Instant::now()); pu.f2_held = None; }
            else if let Some(t) = pu.f2_down.take() { pu.f2_held = Some(t.elapsed()); }
        }
        if slot_for_down.get() == Some(i as usize) {
            if down { seen_for_down.set(true); }
            trigger_for_down.borrow_mut().set_held(down, std::time::Instant::now());
            return;
        }
        if i == 3 {
            let mut h = stop_hold_for_down.borrow_mut();
            if down { h.down_at = Some(std::time::Instant::now()); h.last_hold = None; h.skip_up = false; }
            else if h.skip_up { h.skip_up = false; }
            else if let Some(t) = h.down_at.take() { h.last_hold = Some(t.elapsed()); }
            return;
        }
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
        wire_map(&ui, &mapui);
    // The name keyboard is shared: while RENAME on the preset sheet has it up, its keys go to the sheet, else to the map.
    { let m = Rc::clone(&mapui); let ps = Rc::clone(&preset_ui);
      ui.on_kb_tapped(move |i| {
          let i = i.max(0) as usize;
          let for_sheet = ps.borrow().sheet.as_ref().is_some_and(|s| s.kb.is_some());
          if for_sheet { ps.borrow_mut().pending.push(PresetEv::Kb(i)); } else { m.borrow_mut().pending.push(MapEvent::Kb(i)); }
      }); }
    }
    let map_for_f = Rc::clone(&mapui);
    let deck_for_f = Rc::clone(&deck);
    let play_for_f = Rc::clone(&play);
    // The PRESETS chip (Plaits, Clouds, Beads, Rings, Elements, Braids) opens the preset sheet, as an F2 hold does; any other chip is the app's own.
    { let apps = Rc::clone(&apps); let active = Rc::clone(&active); let pu = Rc::clone(&preset_ui); let weak = ui.as_weak();
      ui.on_rove_action_pressed(move || { if let Some(i) = *active.borrow() {
        if weak.upgrade().is_some_and(|u| u.get_rove_action() == "PRESETS") {
            let mut a = apps.borrow_mut();
            let (n, app) = &mut a[i];
            let mut p = pu.borrow_mut();
            if !p.open && presets::Session::has_presets(n, app.as_mut()) { p.pending.push(PresetEv::Open(i)); }
        } else { apps.borrow_mut()[i].1.rove_action(); }
      } }); }
    let (trigger_for_click, slot_for_click, seen_for_click) = (Rc::clone(&trigger), Rc::clone(&trig_slot), Rc::clone(&trig_down_seen));
    // A tap on an app's own patch bar (Tessera's) opens the preset sheet, the same sheet an F2 hold opens.
    { let (pu, active, apps) = (Rc::clone(&preset_ui), Rc::clone(&active), Rc::clone(&apps));
      ui.on_open_presets(move || {
        if let Some(idx) = *active.borrow() {
            let mut a = apps.borrow_mut();
            let (n, app) = &mut a[idx];
            let mut p = pu.borrow_mut();
            if !p.open && presets::Session::has_presets(n, app.as_mut()) { p.pending.push(PresetEv::Open(idx)); }
        }
      }); }
    let preset_for_click = Rc::clone(&preset_ui);
    ui.on_f_clicked(move |i| { if std::env::var("PLAY_TRACE").is_ok() { eprintln!("cb f_clicked {i}"); }
        // The free F key is the TRIGGER / GATE button: a click that ends a touch (`f_down` was seen) is just the release;
        // a key press with no down event is a trigger.
        if slot_for_click.get() == Some(i as usize) {
            if !seen_for_click.replace(false) { trigger_for_click.borrow_mut().tap(std::time::Instant::now()); }
            return;
        }
        if i == 1 {
            // F2 held opens the preset sheet of an app that has presets; a tap while it is open closes it.
            let mut pu = preset_for_click.borrow_mut();
            if pu.open { pu.pending.push(PresetEv::Btn(0)); pu.f2_down = None; pu.f2_held = None; return; }
            let held = pu.f2_held.take().or_else(|| pu.f2_down.take().map(|t| t.elapsed()));
            if held.is_some_and(|d| d >= PRESET_HOLD) {
                if let Some(idx) = *active_for_f.borrow() {
                    let mut a = apps_for_f.borrow_mut();
                    let (n, app) = &mut a[idx];
                    if presets::Session::has_presets(n, app.as_mut()) { pu.pending.push(PresetEv::Open(idx)); return; }
                }
            }
        }
        if i == 3 {
            let hold = { let mut h = stop_hold.borrow_mut(); match h.down_at.take() { Some(t) => { h.skip_up = true; h.last_hold = None; Some(t.elapsed()) } None => h.last_hold.take() } };
            if let Some(held) = hold.filter(|d| *d >= std::time::Duration::from_millis(500)) {
                let idx = *active_for_f.borrow();
                let system = idx.map_or(true, |k| apps_for_f.borrow()[k].1.system_role().is_some());
                if held >= std::time::Duration::from_millis(1500) || system {
                    sound_for_f.panic();
                    clock::Clock::shared().stop();
                } else if let Some(k) = idx {
                    let mut a = apps_for_f.borrow_mut();
                    a[k].1.stop_sound();
                    sound_for_f.flash(format!("STOPPED: {}  (HOLD MIXER LONGER: PANIC)", a[k].0.to_uppercase()));
                }
                return;
            }
        }
        match i {
        // On the Patch map F2 is ADD (the palette) and F3 is BUS (the bus list); the bar says so.
        1 if active_for_f.borrow().is_none() && play_for_f.borrow().view == PlayView::Map => {
            map_for_f.borrow_mut().pending.push(MapEvent::F(0));
        }
        2 if active_for_f.borrow().is_none() && play_for_f.borrow().view == PlayView::Map => {
            map_for_f.borrow_mut().pending.push(MapEvent::F(1));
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
                    // Any app can be armed (see Routing::options).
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
    let wide_for_timer = Rc::clone(&wide);
    let popouts_for_timer = Rc::clone(&popouts);
    let apps_for_popouts = Rc::clone(&apps);
    let active_for_timer = Rc::clone(&active);
    let host_return_for_timer = Rc::clone(&host_return);
    let host_return_pressed_for_timer = Rc::clone(&host_return_pressed);
    let grid_for_timer = Rc::clone(&grid_held);
    // A connected Push's pad and button LEDs, kept equal to the screen.
    let lights_for_timer = Rc::new(RefCell::new(pad_lights::LightSync::new(led_output::LedOutput::open_all())));
    let home_list_for_timer = Rc::clone(&home_list);
    let home_tiles_for_timer = Rc::clone(&home_tiles);
    let home_tile_for_timer = Rc::clone(&home_tile);
    let play_for_timer = Rc::clone(&play);
    let host_for_timer = Rc::clone(&instance_host);
    let mod_for_timer = Rc::clone(&mod_sheet);
    let preset_for_timer = Rc::clone(&preset_ui);
    let assign_for_timer = Rc::clone(&assign_ui);
    let colour_for_timer = Rc::clone(&colour_ui);
    let persist_for_timer = Rc::clone(&theme_persist);
    let slide_for_timer = Rc::clone(&slide);
    let (trigger_for_timer, slot_for_timer) = (Rc::clone(&trigger), Rc::clone(&trig_slot));
    let pending_reset_timer = Rc::clone(&pending_reset);
    let encoder_tap = Rc::new(RefCell::new(defaults::DoubleTap::default()));
    let shown_top_for_timer = Rc::clone(&shown_top);
    let gens_for_timer: Rc<RefCell<Vec<GenMod>>> = Rc::new(RefCell::new(Vec::new()));
    let modbus_for_mod = Arc::clone(&modbus);
    let tile_pick_for_timer = Rc::clone(&tile_pick);
    let launcher_for_timer=launcher.clone();let tour_for_timer=tour.clone();let style_for_timer=style_host.clone();
    let deck_for_timer=Rc::clone(&deck);
    let map_for_timer=Rc::clone(&mapui);
    let mut previous_visit=None;
    // (app, list row, clicks still to give, frames to live): the rest of a drag across a short pick.
    let mut pick_rest: (usize, i32, i32, u32) = (usize::MAX, 0, 0, 0);
    // What the launcher pictures were last built for (visible app indices, selected app index).
    let mut icon_key:(Vec<usize>,Option<usize>)=(Vec::new(),None);
    let routing_for_timer = Rc::clone(&routing);
    let player_for_timer = Arc::clone(&player_bus);
    let wiring_notes_for_timer = Arc::clone(&note_bus);
    let last_instrument: Rc<std::cell::Cell<Option<usize>>> = Rc::new(std::cell::Cell::new(None));
    let last_instrument_for_timer = Rc::clone(&last_instrument);
    let target_ids_for_timer = target_ids.clone();
    let engine_for_timer = Arc::clone(&engine);
    let show_cpu_for_timer = Arc::clone(&show_cpu);
    let accent_for_timer = Arc::clone(&accent);
    let background_for_timer = Arc::clone(&background);
    let master_volume_for_timer = Arc::clone(&master_volume);
    // The screen recorder: its own small window, the final mix through the bus's recorder tap.
    let rec_tap = Arc::new(audio::RecTap::new());
    engine.set_rec_tap(Arc::clone(&rec_tap));
    // A recorder window is useful on desktop; don't open it on the production-style panel unless requested.
    let mut screen_recorder = if rk3588_panel && std::env::var_os("PORTAMAX_RECORD_CHECK").is_none() {
        None
    } else { Some(recorder::Recorder::new(rec_tap)) };
    let timer = slint::Timer::default();
    let stick_repeat = std::time::Duration::from_millis(120);
    let mut last_stick_step = std::time::Instant::now() - stick_repeat;
    // The on-screen platter's grip: (held last frame, the disc's angle less the pointer's when it came down, the last target).
    let mut platter_grip = (false, 0.0f64, 0.0f64);
    let mut nav_run: (i32, std::time::Instant, u32) = (0, std::time::Instant::now(), 0);
    let mut push2_ui = controller::push2::Host::new(controller.clone());
    let sound_for_timer = sound.clone();
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(33), move || {
        audio_host.poll(&device_state);
        let Some(ui) = ui_weak.upgrade() else { return };
        if let Some(recorder) = screen_recorder.as_mut() {
            recorder.set_screen_viewport((ui.get_live_display_x(),ui.get_live_display_y(),ui.get_live_display_width(),ui.get_live_display_height()));
            recorder.frame(ui.window());
        }
        ui.set_notice(sound_for_timer.toast().unwrap_or_default().into());
        ui.set_audio_connected(audio_host.is_connected());

        // Apps with a window of their own (O&C's focused module): open, update or close it.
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
        // The shared accent is nudged until it stands out from the screen (a colour that already does is not touched).
        theme::publish_global(accent_for_timer.as_hsv().rgb());
        let (dr, dg, db) = { let d = theme::legible_on(accent_for_timer.as_hsv(), background_for_timer.as_hsv().rgb()).rgb(); ((d >> 16) as u8, (d >> 8) as u8, d as u8) };
        ui.set_live_accent(slint::Color::from_rgb_u8(dr, dg, db));
        ui.set_live_bg(slint::Color::from_rgb_u8(br, bg, bb));
        persist_for_timer.borrow_mut().tick(&accent_for_timer, &background_for_timer, std::time::Instant::now(), &theme::path());
        ui.set_live_ink(slint::Color::from_rgb_u8(255, 255, 255));
        ui.set_theme_accent_swatch(slint::Color::from_rgb_u8(ar, ag, ab));
        ui.set_theme_bg_swatch(slint::Color::from_rgb_u8(br, bg, bb));

        // Vol+ / Vol- on the Rove's right edge (the drawn body, docs/ROVE_BODY.md): 5 % a step on the same master volume the
        // audio engine, the Mixer app's Master Volume row and Push 2 use, and the level on the shell's top line.
        let vol_steps = ui.get_volume_delta();
        if vol_steps != 0 {
            ui.set_volume_delta(0);
            let level = portamax_sim::rove_body::apply_volume_steps(&master_volume_for_timer, vol_steps);
            sound_for_timer.flash(format!("VOLUME {}%", (level * 100.0).round() as i32));
        }
        // The Power key: start this simulator again from cold (a new process, the same arguments), then close this one.
        if ui.get_power_requested() {
            ui.set_power_requested(false);
            let started = std::env::current_exe().and_then(|exe| portamax_sim::rove_body::restart_command(&exe, std::env::args_os().skip(1)).spawn());
            match started {
                Ok(_) => { slint::quit_event_loop().ok(); }
                Err(e) => sound_for_timer.flash(format!("RESTART FAILED: {e}")),
            }
        }
        let midi_k1 = controller.take_knob1_delta();
        let midi_k2 = controller.take_knob2_delta();
        // A play-surface app on screen takes the stick, shoulders, depth
        // sensors and MIDI keyboard as instrument controls (see
        // App::play_surface); otherwise they keep navigating as before.
        // The Pads node's Notes cable decides where the pads go (default: the screen), and its
        // outputs need the MIDI keys captured even when no app is to be played.
        routing_for_timer.borrow_mut().set_cable(apps::pads::cable_target(&wiring_notes_for_timer, &apps_for_timer.borrow()));
        if let Some(i) = *active_for_timer.borrow() {
            if wiring_notes_for_timer.instrument_index(&apps_for_timer.borrow()[i].0).is_some() { last_instrument_for_timer.set(Some(i)); }
        }
        let pads_demand = modbus_for_mod.source_requested(apps::pads::ID);
        let capture_keyboard = routing_for_timer.borrow().captures_keyboard(*active_for_timer.borrow(), &apps_for_timer.borrow()) || pads_demand;
        controller.set_keyboard_target_active(capture_keyboard);
        // An app with something assigned to the stick (the generic ASSIGN path) takes the play surface too.
        let play_surface = active_for_timer.borrow().is_some_and(|i| { let a = apps_for_timer.borrow(); a[i].1.play_surface() || a[i].1.assign_takes_surface() });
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
        // While the first-run tour is up it takes the controls: right / OK / a knob click go on, left goes back.
        let (navigation, k1, k2, nav_x, press1, press2) = {
            let mut t = tour_for_timer.borrow_mut();
            if t.active() && !ui.get_splash_active() {
                t.keys(if nav_x != 0 { nav_x.signum() } else { k2.signum() }, press1 || press2);
                (0, 0, 0, 0, false, false)
            } else { (navigation, k1, k2, nav_x, press1, press2) }
        };
        {
            let t = tour_for_timer.borrow();
            ui.set_tour_page(t.page.map_or(-1, |p| p as i32)); ui.set_tour_count(launcher::tour::PAGES.len() as i32);
            ui.set_tour_title(t.title().into()); ui.set_tour_body(t.text().into()); ui.set_tour_last(t.last());
        }
        let grid: [bool; 16] = std::array::from_fn(|i| grid_for_timer.borrow()[i] || controller.pad_down(i));

        // Boot sequence: any input at all dismisses it outright (not
        // just advancing to the next stage), same as the real
        // device's own `any_input` check in os.rs. A timeout instead
        // advances SZYK -> ROVE -> the launcher.
        let splash_stage_now = *splash_stage.borrow(); // a separate `let` so this `Ref` guard drops immediately
        if splash_stage_now.is_some() {
            let any_input = navigation != 0 || k1 != 0 || k2 != 0 || press1 || press2 || grid.iter().any(|&p| p);
            let (logo, alpha, cover, done) = boot_phase(splash_deadline.borrow().elapsed().as_secs_f32());
            if any_input || done {
                // Any input skips to the menu at once; otherwise the fade has run its course.
                *splash_stage.borrow_mut() = None;
                ui.set_splash_active(false);
                ui.set_splash_fading(false);
            } else {
                ui.set_splash_is_szyk(logo != 2);
                ui.set_splash_logo_on(logo != 0);
                ui.set_splash_alpha(alpha);
                ui.set_splash_fade(cover);
                if logo == 0 && cover < 0.999 && cover > 0.0 && ui.get_splash_active() {
                    // The menu fade: the chrome and the menu are live under a black cover that thins out.
                    ui.set_splash_active(false);
                    ui.set_splash_fading(true);
                }
                if ui.get_splash_active() {
                    return; // still on a logo or black: skip every other per-frame update below
                }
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
        controller.set_keyboard_target_active(routing_for_timer.borrow().captures_keyboard(*active_for_timer.borrow(), &apps_ref) || modbus_for_mod.source_requested(apps::pads::ID));
        let options = controller::performance::Routing::options(&apps_ref);
        if *target_ids_for_timer.borrow() != options {
            set_model!(ui, get_keyboard_options, set_keyboard_options, controller::performance::Routing::option_names(&apps_ref).into_iter().map(slint::SharedString::from).collect::<Vec<_>>());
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
        // The platter (src/platter.rs): the app on screen says what it wants of the motor; the on-screen disc, the wheel
        // over it and the arrow keys are the simulator's hand. The Rove has no joystick, so the disc is always here and
        // always shows the simulated platter's real angle. Double-click on it sets it spinning at 33 rpm (a simulator
        // aid: a real motor command) while no app asks for the motor.
        {
            let bench = portamax_sim::platter::Bench::shared();
            bench.start();
            // A wide app on screen: the shell commands the platter (detents between the panels) while it pans, the app
            // keeps it when it has a use for it (`WideShell::step` decides, a frame behind the motor command).
            let wide_app = active_for_timer.borrow().is_some_and(|i| apps_ref[i].1.wide().is_some());
            // the shell's command wins while it owns the platter (the pan, or the bar's platter-mode tile set to PAN)
            let shell_motor = if wide_app { wide_for_timer.borrow().motor() } else { None };
            let motor = shell_motor.or_else(|| active_for_timer.borrow().and_then(|i| apps_ref[i].1.platter()));
            // An app left running in the background keeps the motor while the app on screen has no use for the platter.
            let command = motor.or_else(|| apps_ref.iter().find_map(|(_, a)| if a.needs_background_audio() { a.platter() } else { None }));
            let command = command.or_else(|| {
                if ui.get_live_platter_spin() { Some(portamax_sim::platter::Motor::spin(33.0, portamax_sim::platter::MAX_TORQUE_MNM * 0.6)) } else { None }
            });
            bench.port.set_motor(command.unwrap_or(portamax_sim::platter::Motor::OFF));
            ui.set_live_platter_shown(true);
            let held = ui.get_live_platter_held();
            let wheel = ui.get_live_platter_wheel() as f64;
            ui.set_live_platter_wheel(0.0);
            let raw = (ui.get_live_platter_px() as f64).atan2(-(ui.get_live_platter_py() as f64));
            let (angle, vel) = bench.with(|sim| {
                // the pointer's angle is unwrapped against the disc, so a drag round and round keeps counting
                let turn = std::f64::consts::TAU;
                if held && !platter_grip.0 { platter_grip.1 = sim.model.angle - raw; }
                let mut target = raw + platter_grip.1;
                if held { target += ((platter_grip.2 - target) / turn).round() * turn; platter_grip.2 = target; } else { platter_grip.2 = sim.model.angle; }
                platter_grip.0 = held;
                portamax_sim::platter::shell_hand(sim, held, target, wheel, ui.get_live_platter_keys(), 0.033);
                (sim.model.angle, sim.model.vel)
            }).unwrap_or((0.0, 0.0));
            ui.set_live_platter_angle(angle.to_degrees().rem_euclid(360.0) as f32);
            // An app that has no use for the motor sees the platter as a jog wheel: turning it by hand scrolls
            // (half a turn a second is a full push on the old stick's vertical axis).
            // On the home screen (main menu) the platter controls nothing: no jog, no scrolling of the tiles.
            let jog = if !is_home && motor.is_none() && held && !wide_app { (vel / std::f64::consts::PI).clamp(-1.0, 1.0) as f32 } else { 0.0 };
            ui.set_live_stick_y(jog);
        }
        let clicks = ui.get_live_stick_clicks();
        let (l1p, r1p) = (ui.get_l1_presses(), ui.get_r1_presses());
        ui.set_live_stick_clicks(0); ui.set_l1_presses(0); ui.set_r1_presses(0);
        let surface = controller.play_surface_input(Input {
            grid,
            pad_pressure: std::array::from_fn(|i| if grid[i] { let real = controller.pad_pressure[i].get(); if real > 0. { real } else { app::SIM_PAD_PRESSURE } } else { 0. }),
            stick: [ui.get_live_stick_x(), -ui.get_live_stick_y()],
            stick_click: clicks > 0,
            hands: [if rk3588 { 0.0 } else { ui.get_live_hand_l() }, ui.get_live_hand_r()],
            shoulders: [ui.get_live_l1_held(), ui.get_live_r1_held()],
            shoulder_press: [l1p > 0, r1p > 0],
            ..Default::default()
        });
        let mut input = Input { navigation_steps: navigation, knob1: k1, knob2: k2, nav_x, knob1_press: press1, knob2_press: press2, ..surface };
        if rk3588 { input.hands[0] = 0.0; input.zones[0] = None; }
        // In a play app's menu L1 does nothing: its play-view jobs (peek, set a dial) have no dials to act on there.
        if let Some(i) = *active_for_timer.borrow() {
            if apps_ref[i].1.play_surface() && apps_ref[i].1.play_column().is_none() && !apps_ref[i].1.owns_shoulders() {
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
        // The preset sheet takes the controls while it is open (src/presets/keys.rs has the whole table): up/down a row,
        // left/right a page, L1 + left/right the chips, SELECT loads, L1 + SELECT or R1 closes, the pads are chips and rows.
        // While RENAME has the keyboard up the same controls drive the keyboard.
        {
            let mut pu = preset_for_timer.borrow_mut();
            if pu.open {
                if pu.sheet.as_ref().is_some_and(|s| s.kb.is_some()) {
                    let (dx, dy, press, cancel) = presets::keys::keyboard_keys(&input);
                    if dx != 0 || dy != 0 || press || cancel { pu.pending.push(PresetEv::KbKeys(dx, dy, press, cancel)); }
                    pu.pads = input.grid;
                } else {
                    let mut prev = pu.pads;
                    for c in presets::keys::sheet_cmds(&input, ui.get_live_l1_held(), &mut prev) { pu.pending.push(c.into()); }
                    pu.pads = prev;
                }
                input.navigation_steps = 0; input.nav_x = 0; input.knob1 = 0; input.knob2 = 0; input.knob1_press = false; input.knob2_press = false;
                input.shoulder_press = [false, false]; input.shoulders = [false, false]; input.grid = [false; 16];
            }
            // An app's own on-screen presets button (the Pedalboard's BOARDS) asks for the same sheet an F2 hold opens.
            if let Some(i) = *active_for_timer.borrow() {
                if !pu.open && apps_ref[i].1.take_preset_request() { pu.pending.push(PresetEv::Open(i)); }
            }
            preset_frame(&ui, &mut pu, &mut apps_ref, *active_for_timer.borrow());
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
                if changed("deck_names", &dn) { set_model!(ui, get_deck_names, set_deck_names, dn.iter().map(|s| slint::SharedString::from(s.clone())).collect::<Vec<_>>()); }
                if changed("deck_pinned", &dp) { set_model!(ui, get_deck_pinned, set_deck_pinned, (0..16).map(|i| i < 8 && d.pinned[i].is_some()).collect::<Vec<_>>()); }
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
        player_for_timer.publish(&input);
        let held_grid = input.grid;
        let mut input = routing_for_timer.borrow_mut().route(*active_for_timer.borrow(), &mut apps_ref, input);
        let parameter_touch = pending_parameter.borrow_mut().take();
        let board_touch = pending_board.borrow_mut().take();
        for (_, app) in apps_ref.iter_mut() { app.background_tick(); }
        let play_idx = routing_for_timer.borrow().target(*active_for_timer.borrow());
        let overlay = play_idx.map(|i| apps_ref[i].1.grid_led_overlay());
        push2_ui.performance_overlay(overlay);

        if is_home {
            host_return_for_timer.set(None);
            assign_home(&ui, &mut assign_for_timer.borrow_mut());
            colour_home(&ui, &mut colour_for_timer.borrow_mut());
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
            slot_for_timer.set(None); trigger_for_timer.borrow_mut().select(&modbus_for_mod, None, None); ui.set_trig_slot(0); ui.set_trig_held(false);
            let deck_pads = deck_for_timer.borrow().pad_lights();
            show_pads(&ui, &mut lights_for_timer.borrow_mut(), pad_lights::compose(deck_pads.unwrap_or_else(|| overlay.unwrap_or([led_output::PadColor::Off; 16])), held_grid));

            // Home follows the Settings colour wheel (accent + background); only the ink is fixed.
            ui.set_live_ink(slint::Color::from_rgb_u8(237,237,237));
            apply_flavour(&ui, "");
            let names_all:Vec<_>=apps_ref.iter().map(|(n,_)|n.clone()).collect();
            let listed_n=names_all.iter().filter(|n|launcher::Launcher::listed(n)).count();
            let mut browser=launcher_for_timer.borrow_mut();let mut list=home_list_for_timer.borrow_mut();
            ui.set_home_tiles(home_tiles_for_timer.get());
            let play_view = play_for_timer.borrow().view;
            if std::env::var("PLAY_TRACE").is_ok() { thread_local!{ static LAST: std::cell::Cell<u8> = std::cell::Cell::new(99); } let v = play_view as u8; if LAST.with(|l| l.replace(v)) != v { eprintln!("tick: play_view={v} is_home={}", is_home); } }
            if play_view != PlayView::Off {
                let mut p = play_for_timer.borrow_mut();
                let dx = if nav_x != 0 { nav_x.signum() } else { k2.signum() };
                let mut open_app: Option<String> = None;
                match p.view {
                    PlayView::Map => {
                        let mut leave = false;
                        { let mut m = map_for_timer.borrow_mut(); m.focus = routing_for_timer.borrow().pinned().or(last_instrument_for_timer.get()).and_then(|i| apps_ref.get(i)).map(|(n, _)| n.clone()); map_frame(&ui, &mut m, &mut p.roles, &mut apps_ref, Some(&mut *host_for_timer.borrow_mut()), &wiring, &mut open_app, &mut leave, MapNav { dx, dy: navigation.signum(), press: press1, cancel: press2, l1: ui.get_live_l1_held(), r1: ui.get_live_r1_held(), fit: clicks > 0 }); }
                        if leave { p.view = PlayView::Off; }
                    }
                    PlayView::Off => {}
                }
                ui.set_play_view(match p.view { PlayView::Off => 0, PlayView::Map => 5 });
                ui.set_hint_text(if map_for_timer.borrow().kb.is_some() { "\u{25C0}\u{25B6}\u{25B2}\u{25BC} KEY \u{B7} SELECT TYPE \u{B7} L1 + SELECT CANCEL" } else { "\u{25C0}\u{25B6} CHOOSE \u{B7} SELECT OPEN \u{B7} F1 HOME" }.into());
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
                ui.set_home_total(listed_n as i32);
                ui.set_hint_text(home_tile_hint(sel, listed_n).into());
                // L1 + click anywhere on Home: the Controls page (device diagram, bindings).
                if pick.is_none() && press2 {
                    if let Some(idx) = apps_ref.iter().position(|(n, _)| n == "Controller") { apps_ref[idx].1.on_enter(); ui.set_active_app_name(apps_ref[idx].0.as_str().into()); *active_for_timer.borrow_mut() = Some(idx); browser.visit(idx); }
                }
                if let Some(tile) = pick {
                    match home_tile_action(tile) {
                        HomeTileAction::Play => { play_for_timer.borrow_mut().view = PlayView::Map; }
                        HomeTileAction::List(category) => { browser.category = category; list.selected = 0; home_tiles_for_timer.set(false); }
                        HomeTileAction::App(name) => {
                            if let Some(idx) = apps_ref.iter().position(|(n, _)| n == name) { apps_ref[idx].1.on_enter(); ui.set_active_app_name(apps_ref[idx].0.as_str().into()); *active_for_timer.borrow_mut() = Some(idx); browser.visit(idx); }
                        }
                        HomeTileAction::Role(role) => {
                            if let Some(idx) = apps_ref.iter().position(|(_, a)| a.system_role() == Some(role)) { apps_ref[idx].1.on_enter(); ui.set_active_app_name(apps_ref[idx].0.as_str().into()); *active_for_timer.borrow_mut() = Some(idx); browser.visit(idx); }
                        }
                    }
                }
            } else if launcher_styles::current() == launcher_styles::LauncherStyle::Classic {
            if k2!=0 {browser.cycle(k2.signum());list.selected=0;}
            let indices=browser.indices(&names_all);
            list.selected=list.selected.min(indices.len().saturating_sub(1));
            list.navigate(k1,indices.len(),nav_speed.get() as i32);list.navigate_steps(navigation,indices.len());
            if press1 && !indices.is_empty(){let idx=indices[list.selected];apps_ref[idx].1.on_enter();ui.set_active_app_name(apps_ref[idx].0.as_str().into());*active_for_timer.borrow_mut()=Some(idx);browser.visit(idx);}
            let home_rows = if rk3588 { ui.get_live_home_row_capacity().max(1) as usize } else { HOME_VISIBLE_ROWS };
            let(start,end)=list.centered_scroll_window(home_rows,indices.len());
            ui.set_home_offset(start as i32);ui.set_home_selected(list.selected.saturating_sub(start) as i32);ui.set_home_more_above(start>0);ui.set_home_more_below(end<indices.len());
            set_model!(ui, get_home_names, set_home_names, indices[start..end].iter().map(|i|slint::SharedString::from(names_all[*i].as_str())).collect::<Vec<_>>());
            set_model!(ui, get_home_ids, set_home_ids, indices[start..end].iter().map(|i|*i as i32).collect::<Vec<_>>());
            set_model!(ui, get_home_running, set_home_running, indices[start..end].iter().map(|i|apps_ref[*i].1.running()==Some(true)).collect::<Vec<_>>());
            ui.set_home_find_query(browser.query.as_str().into());ui.set_home_category(browser.category as i32);ui.set_home_total(listed_n as i32);ui.set_home_count(indices.len() as i32);
            let name=indices.get(list.selected).map(|i|names_all[*i].as_str()).unwrap_or("");
            {let key=(indices[start..end].to_vec(),indices.get(list.selected).copied());
            if key!=icon_key{set_launcher_icons(&ui,name);icon_key=key;}}
            ui.set_home_title(name.into());ui.set_home_description(if name.is_empty(){"Open an app to add it to your recent list.".to_string()}else{launcher::description(name)}.into());ui.set_home_family(if name.is_empty(){"WELCOME"}else{launcher::CATEGORIES[launcher::category(name)]}.into());
            } else {
            // A launcher style (DECK, ORBIT, WALL, MARQUEE, SHELF): the same keys as the list, painted from src/launcher_styles.rs.
            let style = launcher_styles::current();
            let mut host = style_for_timer.borrow_mut();
            host.sync_names(&names_all);
            host.b.set_running(&apps_ref.iter().map(|(_, a)| a.running() == Some(true)).collect::<Vec<_>>());
            host.b.set_recent(&browser.recent);
            if browser.category != host.cat_seen { host.cat_seen = browser.category; host.b.set_category(browser.category.min(launcher_styles::RECENT)); }
            let dx = if nav_x != 0 { nav_x.signum() } else { k2.signum() };
            let dy = if navigation != 0 { navigation.signum() } else { k1.signum() };
            use launcher_styles::Cmd;
            if dx < 0 { host.b.command(Cmd::Left); } else if dx > 0 { host.b.command(Cmd::Right); }
            if dy < 0 { host.b.command(Cmd::Up); } else if dy > 0 { host.b.command(Cmd::Down); }
            if l1p > 0 { host.b.command(Cmd::CatPrev); }
            if r1p > 0 { host.b.command(Cmd::CatNext); }
            if press2 { host.b.command(Cmd::Find); }
            if clicks > 0 { host.b.command(Cmd::Fav); }
            if press1 { host.b.command(Cmd::Ok); }
            ui.set_hint_text(match style {
                launcher_styles::LauncherStyle::Marquee => "\u{25B2}\u{25BC} CHOOSE \u{B7} \u{25C0}\u{25B6} SECTION \u{B7} SELECT OPEN \u{B7} F1 HOME",
                launcher_styles::LauncherStyle::Wall => "\u{25C0}\u{25B6}\u{25B2}\u{25BC} MOVE \u{B7} L1 R1 SECTION \u{B7} SELECT OPEN \u{B7} F1 HOME",
                _ => "\u{25C0}\u{25B6} CHOOSE \u{B7} \u{25B2}\u{25BC} SECTION \u{B7} SELECT OPEN \u{B7} F1 HOME",
            }.into());
            if let Some(idx) = host.tick(&ui, style, false) {
                if idx < apps_ref.len() { apps_ref[idx].1.on_enter(); ui.set_active_app_name(apps_ref[idx].0.as_str().into()); *active_for_timer.borrow_mut() = Some(idx); browser.visit(idx); }
            }
            }
        } else {
            let mut idx = active_for_timer.borrow().unwrap();
            // A host (Busker) can send the player into one of its apps full screen; the chip returns.
            if apps_ref[idx].0 == "Busker" {
                host_return_for_timer.set(None);
                if let Some(name) = apps_ref[idx].1.take_open_request() {
                    if let Some(t) = apps_ref.iter().position(|(n, _)| *n == name) {
                        host_return_for_timer.set(Some(idx));
                        apps_ref[t].1.on_enter();
                        *active_for_timer.borrow_mut() = Some(t);
                        idx = t;
                    }
                }
            } else if host_return_pressed_for_timer.take() {
                if let Some(h) = host_return_for_timer.take() {
                    apps_ref[h].1.on_enter();
                    *active_for_timer.borrow_mut() = Some(h);
                    idx = h;
                }
            }
            host_return_pressed_for_timer.set(false);
            ui.set_host_return_label(if host_return_for_timer.get().is_some() { "\u{2039} BUSKER".into() } else { "".into() });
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
            // An app of its own colour (the COLOUR sheet) wears it, flavoured or not; legibility is the sheet's job.
            if flavour::lookup_by_name(apps_ref[idx].0.as_str()).is_none() {
                if let Some(h) = theme::app_override(apps_ref[idx].0.as_str()) {
                    let c = h.rgb();
                    ui.set_live_accent(slint::Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8));
                }
            }
            apply_flavour(&ui, apps_ref[idx].0.as_str());
            // Set every tick (not just on the home-list transition
            // that first entered an app) -- F1/F2/F4's own shortcuts
            // jump straight into an app without going through that
            // path, so the title would otherwise keep showing
            // whatever app was active before.
            ui.set_active_app_name(apps_ref[idx].0.as_str().into());
            let app_name = apps_ref[idx].0.clone();
            // A plain menu has the whole screen: show many rows. Instrument screens keep a short list.
            let visible_rows = if ui.get_active_kind() == 0 { if rk3588 { ui.get_live_menu_row_capacity().max(1) as usize } else { WIDE_MENU_ROWS } } else { VISIBLE_ROWS };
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
                        let (rows, _, _, _, top, _) = menu_window(app.as_mut(), wide_menu, visible_rows);
                        let selected = app.slint_selected();
                        let levels = app.slint_levels(visible_rows);
                        let r = (c.row - top as i32).max(0) as usize;
                        let shape = app.slint_row_shapes().get(c.row.max(0) as usize).and_then(|sh| sh.fraction());
                        let cur = shape.or_else(|| levels.get(r).copied().flatten()).or_else(|| rows.get(r).and_then(|(_, v, g)| if *g { None } else { value_norm(v) }));
                        match cur {
                            None => done = true,
                            Some(cur) => {
                                match c.ctl.step(cur) {
                                    None => done = true,
                                    Some(steps) => {
                                        if c.row != selected as i32 { input.navigation_steps += c.row - selected as i32; }
                                        input.knob2 += steps;
                                    }
                                }
                            }
                        }
                    }
                }
                if done { *sl = None; }
            }
            if let Some((target, touch)) = parameter_touch {
                if target == idx {
                    // The touch names a row of the whole list; walk from where the app's selection is now.
                    input.navigation_steps += touch.steps_from(app.slint_selected());
                    if touch.delta != paramlist::TOUCH_SELECT {
                        // A drag across a short pick (touch_range.rs) asks for several items at once, and many apps take one
                        // click per frame (they use the sign of the encoder): the first goes now, the rest one per frame.
                        let pick = touch.delta.abs() > 1 && matches!(app.slint_row_shapes().get(touch.row.max(0) as usize), Some(app::RowShape::Choice(..)));
                        if pick {
                            let first = touch.delta.signum();
                            input.knob2 += first;
                            let more = touch.delta - first;
                            pick_rest = if pick_rest.0 == idx && pick_rest.1 == touch.row { (idx, touch.row, pick_rest.2 + more, 45) } else { (idx, touch.row, more, 45) };
                        } else {
                            input.knob2 += touch.delta;
                        }
                        if app.row_tap_presses_select() { input.knob1_press |= touch.activate; } // one tap selects and activates
                    }
                }
            }
            if !matches!(parameter_touch, Some((t, _)) if t == idx) && pick_rest.0 == idx && pick_rest.2 != 0 {
                if pick_rest.3 == 0 { pick_rest = (usize::MAX, 0, 0, 0); } else {
                    pick_rest.3 -= 1;
                    input.navigation_steps += pick_rest.1 - app.slint_selected() as i32;
                    input.knob2 += pick_rest.2.signum();
                    pick_rest.2 -= pick_rest.2.signum();
                }
            }
            if app.wide().is_some() {
                portamax_sim::theme::set_native(&app_name, portamax_sim::ui_kit::wide_kit::NATIVE_ACCENT);
                portamax_sim::ui_kit::wide_kit::set_accent(portamax_sim::theme::accent_for(&app_name, portamax_sim::ui_kit::wide_kit::NATIVE_ACCENT));
            }
            {
                let mut cu = colour_for_timer.borrow_mut();
                colour_pre(&mut cu, &mut input, idx, ui.get_live_l1_held(), ui.get_live_title_held(), std::time::Instant::now());
                colour_apply(&mut cu, &app_name, &background_for_timer);
                colour_frame(&ui, &cu);
            }
            // The hardware encoder click twice in the menu = the same double tap as on the screen: the selected row
            // goes back to its default (the play view already has knob 2 press = reset the pair).
            let encoder_reset = if input.knob1_press && !ui.get_pc_active() && encoder_tap.borrow_mut().tap(0x454E_0000 | idx as u64, 0.0, 0.0, std::time::Instant::now()) { Some(app.slint_selected()) } else { None };
            {
                let mut au = assign_for_timer.borrow_mut();
                assign_pre(&mut au, &mut input, idx, ui.get_live_l1_held());
            }
            if app.wide().is_some() {
                wide_for_timer.borrow_mut().step(app.as_mut(), &app_name, &mut input, 0.033);
            }
            if app_name=="LIQUID LIGHT"{
                app.slint_pointer_pick(602.,if ui.get_liquid_advanced(){0.}else{1.});
            }
            app.tick(&input);
            if app_name=="PSYCHE" {
                let rows=app.slint_rows();
                if rows.len()==87{
                    let values:Vec<f32>=rows.iter().map(|(_,v,_)|v.parse::<f32>().unwrap_or(0.0)).collect();
                    let state:Vec<slint::SharedString>=rows.iter().map(|(_,v,_)|v.as_str().into()).collect();
                    if !refresh_model(&ui.get_psyche_values(),&values){ui.set_psyche_values(Rc::new(slint::VecModel::from(values)).into());}
                    if !refresh_model(&ui.get_psyche_state(),&state){ui.set_psyche_state(Rc::new(slint::VecModel::from(state)).into());}
                }
                if let Some((w,h,rgb))=portamax_sim::apps::psyche::take_native_preview(){
                    let mut buf=slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w,h);
                    for (dst,src) in buf.make_mut_slice().iter_mut().zip(rgb.chunks_exact(3)){*dst=slint::Rgba8Pixel{r:src[0],g:src[1],b:src[2],a:255};}
                    ui.set_psyche_preview(slint::Image::from_rgba8(buf));
                }
            }
            if app_name=="DJ" {
                let rows=app.slint_rows();
                if rows.len()>=122{// DJ may append library rows after the fixed 122 (src/apps/dj.rs MODEL_ROWS)
                    let mut values=vec![0.0_f32;122];
                    let num=|idx:usize|rows[idx].1.parse::<f32>().unwrap_or(0.0);
                    let visual=app.slint_visual();
                    let mut wave=Vec::with_capacity(5416);
                    let mut cues=Vec::with_capacity(32);
                    for i in 0..4{
                        let b=i*14;
                        values[b+2]=num(b+2).clamp(0.0,1.0);
                        values[b+4]=num(b+4).clamp(0.0,1.0);
                        values[b+5]=((num(b+5)-0.5)/1.5).clamp(0.0,1.0);
                        for j in 6..=8{values[b+j]=((num(b+j)+24.0)/30.0).clamp(0.0,1.0);}
                        let mask=rows[b+10].1.parse::<u32>().unwrap_or(0);
                        for j in 0..8{cues.push(mask&(1<<j)!=0);}
                        for j in 0..320{wave.push(visual.get(i*320+j).copied().unwrap_or(0.0).clamp(0.0,1.0));}
                    }
                    // Library extras after the four decks: 8 match values, then 8 energy values.
                    for j in 1280..visual.len().max(1320){wave.push(visual.get(j).copied().unwrap_or(0.0).clamp(0.0,1.0));}
                    values[56]=num(56).clamp(0.0,3.0);
                    values[57]=num(57).clamp(0.0,1.0);
                    values[58]=num(58).clamp(0.0,1.0);
                    values[61]=num(61).clamp(0.0,9.0);
                    for i in 72..116{values[i]=num(i);}
                    values[120]=num(120);
                    values[88]=values[88].clamp(0.,3.);values[89]=values[89].clamp(0.,5.);
                    let state:Vec<slint::SharedString>=rows.iter().map(|(_,v,_)|v.as_str().into()).collect();
                    if !refresh_model(&ui.get_dj_state(),&state){ui.set_dj_state(Rc::new(slint::VecModel::from(state)).into());}
                    if !refresh_model(&ui.get_dj_values(),&values){ui.set_dj_values(Rc::new(slint::VecModel::from(values)).into());}
                    if !refresh_model(&ui.get_dj_wave(),&wave){ui.set_dj_wave(Rc::new(slint::VecModel::from(wave)).into());}
                    {
                        // Real bitmap waveforms: one RGBA picture per strip, rebuilt each frame the DJ is on screen.
                        let imgs:Vec<slint::Image>=app.slint_images().into_iter().map(|(w,h,px)|{
                            let buf=slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&px,w,h);
                            slint::Image::from_rgba8(buf)}).collect();
                        ui.set_dj_images(Rc::new(slint::VecModel::from(imgs)).into());
                    }
                    if !refresh_model(&ui.get_dj_cues(),&cues){ui.set_dj_cues(Rc::new(slint::VecModel::from(cues)).into());}
                }
            }
            if app_name=="Busker" {
                if let Some((text,num,picker))=app.slint_panel(){
                    let text:Vec<slint::SharedString>=text.iter().map(|s|s.as_str().into()).collect();
                    let picker:Vec<slint::SharedString>=picker.iter().map(|s|s.as_str().into()).collect();
                    if !refresh_model(&ui.get_busker_text(),&text){ui.set_busker_text(Rc::new(slint::VecModel::from(text)).into());}
                    if !refresh_model(&ui.get_busker_num(),&num){ui.set_busker_num(Rc::new(slint::VecModel::from(num)).into());}
                    if !refresh_model(&ui.get_busker_picker(),&picker){ui.set_busker_picker(Rc::new(slint::VecModel::from(picker)).into());}
                }
            }
            if app_name=="LIQUID LIGHT" {
                let state=app.slint_rows();
                if state.len()>=109 {
                    let num=|idx:usize|state[idx].1.trim_end_matches('%').parse::<f32>().unwrap_or(0.0);
                    let mut values=vec![num(64),num(65),num(66),num(40)*10.0,num(41),num(1),num(15),num(53),num(62),num(63),num(71),num(72),num(73),num(74),num(75)*10.0,num(76),num(77),num(78),num(79),num(80),num(81),num(86),num(87),num(88),num(89),num(90),num(91),num(92),num(6),num(2),num(47),num(106),num(94),num(95),num(97),num(100),num(51),num(52),num(69)];
                    // Slots 0..38 stay stable. Detail faders address 39 + native row.
                    values.extend((0..107).map(|row| match row {
                        28|29=>num(row)*10.0,
                        34=>state[row].1.trim_end_matches('°').parse::<f32>().unwrap_or(0.0).to_radians()*100.0,
                        68=>state[row].1.trim_end_matches(":1").parse::<f32>().unwrap_or(0.0)*10.0,
                        103=>state[row].1.trim_end_matches('°').parse::<f32>().unwrap_or(0.0),
                        _=>num(row),
                    }));
                    values.extend([num(107),num(108)]);
                    if !refresh_model(&ui.get_liquid_values(),&values){ui.set_liquid_values(Rc::new(slint::VecModel::from(values)).into());}
                    let values:Vec<slint::SharedString>=state.iter().map(|(_,v,_)|v.as_str().into()).collect();
                    if !refresh_model(&ui.get_liquid_state(),&values){ui.set_liquid_state(Rc::new(slint::VecModel::from(values)).into());}
                }
                if let Some(rgb)=portamax_sim::apps::liquid_light::take_preview(){
                    let mut buf=slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(portamax_sim::apps::liquid_light::THUMB_W,portamax_sim::apps::liquid_light::THUMB_H);
                    for (dst,src) in buf.make_mut_slice().iter_mut().zip(rgb.chunks_exact(3)){*dst=slint::Rgba8Pixel{r:src[0],g:src[1],b:src[2],a:255};}
                    ui.set_liquid_preview(slint::Image::from_rgba8(buf));
                }
            }
            if app_name=="MILK" {
                let state=app.slint_rows();
                if state.len()>=25 {
                    let mix=state[22].1.split('%').next().and_then(|v|v.parse::<f32>().ok()).unwrap_or(0.0);
                    ui.set_milk_mix(mix);
                    if state.len()>=37 {
                        let fx:Vec<f32>=state[25..34].iter().map(|(_,v,_)|v.parse::<f32>().unwrap_or(0.0)).collect();
                        if !refresh_model(&ui.get_milk_fx(),&fx){ui.set_milk_fx(Rc::new(slint::VecModel::from(fx)).into());}
                    }
                    if state.len()>=104 {
                        let mut values=Vec::<f32>::with_capacity(9);
                        values.push(state[71].1.parse().unwrap_or(0.0));
                        for i in 0..8 { values.push(state[74+i*4].1.parse().unwrap_or(0.0)); }
                        if !refresh_model(&ui.get_milk_mod_values(),&values){ui.set_milk_mod_values(Rc::new(slint::VecModel::from(values)).into());}
                    }
                    if state.len()>=118{ui.set_milk_video_opacity(state[107].1.parse::<f32>().unwrap_or(100.0));}
                    if state.len()>=124{let values:Vec<f32>=state[120..124].iter().map(|(_,v,_)|v.parse::<f32>().unwrap_or(0.0)).collect();if !refresh_model(&ui.get_milk_generator_values(),&values){ui.set_milk_generator_values(Rc::new(slint::VecModel::from(values)).into());}}
                    if state.len()>=129{ui.set_milk_demo_level(state[125].1.parse::<f32>().unwrap_or(35.0));}
                    let values:Vec<slint::SharedString>=state.iter().map(|(_,v,_)|v.as_str().into()).collect();
                    if !refresh_model(&ui.get_milk_state(),&values){ui.set_milk_state(Rc::new(slint::VecModel::from(values)).into());}
                }
                for (d,pixels) in portamax_sim::apps::milk::take_thumbnails().into_iter().enumerate(){
                    if let Some(rgb)=pixels {
                        let mut buf=slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(portamax_sim::apps::milk::THUMB_W,portamax_sim::apps::milk::THUMB_H);
                        for (dst,src) in buf.make_mut_slice().iter_mut().zip(rgb.chunks_exact(3)){*dst=slint::Rgba8Pixel{r:src[0],g:src[1],b:src[2],a:255};}
                        let image=slint::Image::from_rgba8(buf);
                        if d==0{ui.set_milk_preview_a(image);}else if d==1{ui.set_milk_preview_b(image);}else{ui.set_milk_video_preview(image);}
                    }
                }
            }
            let asg_hint = {
                let mut au = assign_for_timer.borrow_mut();
                assign_post(&ui, &mut au, app.as_mut(), &app_name);
                if let Some(n) = au.notice.take() { sound_for_timer.flash(n); }
                assign_hint(&au, ui.get_assign_learning())
            };
            if let Some((target, row)) = pending_reset_timer.borrow_mut().take() {
                if target == idx { app.reset_row(row); *slide_for_timer.borrow_mut() = None; }
            }
            if let Some(row) = encoder_reset { app.reset_row(row); }
            if play_idx == Some(idx) { push2_ui.performance_overlay(Some(app.grid_led_overlay())); }
            push2_ui.present(&app_name, Some(app.as_mut()));

            apply_scale_visual(&ui, app.slint_scale_info());
            let (rows, selected_in_window, more_above, more_below, m_top, m_total) = menu_window(app.as_mut(), wide_menu, visible_rows);
            let levels = app.slint_levels(visible_rows);
            let names: Vec<slint::SharedString> = rows.iter().map(|(n, _, _)| n.as_str().into()).collect();
            let values: Vec<slint::SharedString> = rows.iter().map(|(_, v, _)| v.as_str().into()).collect();
            let is_group: Vec<bool> = rows.iter().map(|(_, _, g)| *g).collect();
            // How each shown row is drawn: the app's own shapes (slider with its true fill, toggle, choice,
            // plain), cut to the window. A list whose shapes do not line up with its rows draws plain.
            let (kind_values, level_values, count_values): (Vec<i32>, Vec<f32>, Vec<i32>) = if !levels.is_empty() {
                let l: Vec<f32> = levels.iter().map(|l| l.unwrap_or(-1.0)).collect();
                (l.iter().map(|v| if *v >= 0.0 { 1 } else { 0 }).collect(), l, vec![0; levels.len()])
            } else {
                // The paged full-width menu knows where its window sits in the list; a narrow side list (each app
                // windows it its own way) is found in the whole list by its rows, so it draws the same bars.
                let shapes = app.slint_row_shapes();
                let first = if wide_menu { Some(m_top) } else { window_start(&app.slint_rows(), &rows, m_top) };
                match first { Some(first) => app::shape_models(&shapes, first, rows.len()), None => app::shape_models(&[], 0, rows.len()) }
            };
            // A finger is down on a row and the window moved under it (the list re-centred on the row it
            // just changed): rebuilding the rows now would destroy the row being touched, so the window
            // waits until the finger lifts. Values keep updating while the rows are the same.
            // (A press that never reports its release, a row destroyed by a page change, lets go after ~3 s.)
            thread_local! { static HELD_FRAMES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
            let mut held = ui.get_menu_touching() && !model_matches(&ui.get_row_names(), &names);
            if held {
                let n = HELD_FRAMES.with(|h| { h.set(h.get() + 1); h.get() });
                if n > 100 { ui.set_menu_touching(false); held = false; }
            } else {
                HELD_FRAMES.with(|h| h.set(0));
            }
            if !held {
                // Keep row gesture targets alive across ordinary live value updates.
                if !model_matches(&ui.get_row_names(), &names) {
                    set_model!(ui, get_row_names, set_row_names, names);
                }
                set_model!(ui, get_row_values, set_row_values, values);
                set_model!(ui, get_row_is_group, set_row_is_group, is_group);
                set_model!(ui, get_row_levels, set_row_levels, level_values);
                set_model!(ui, get_row_kinds, set_row_kinds, kind_values);
                set_model!(ui, get_row_counts, set_row_counts, count_values);
                ui.set_selected_row(selected_in_window as i32);
                ui.set_more_above(more_above);
                ui.set_more_below(more_below);
                ui.set_menu_top(m_top as i32);
                ui.set_menu_total(m_total as i32);
                shown_top_for_timer.set(app.slint_selected() as i32 - selected_in_window as i32);
            }
            ui.set_menu_visible(visible_rows as i32);
            ui.set_transport_label(match app.running() {
                Some(true) => "RUNNING".into(),
                Some(false) => "STOPPED".into(),
                None => slint::SharedString::from(""),
            });
            ui.set_grid_mode_label(app.grid_mode_label().unwrap_or("").into());
            ui.set_transport_action(app.transport_action().unwrap_or("").into());
            let hint = asg_hint.map_or_else(|| app.hint(), |h| h.to_string());
            ui.set_notice(sound_for_timer.toast().unwrap_or_else(|| contract::notice(&app_name, &contract::hint_problems(&hint))).into());
            ui.set_hint_text(hint.into());
            ui.set_pad_lock_available(app.supports_pad_lock());
            {
                let spec = trigger_buttons::spec_for(&app_name);
                let slot = spec.and_then(|_| trigger_buttons::slot(app.transport_action().is_some(), app.grid_mode_label().is_some() || app.supports_pad_lock() || !ui.get_midi_target_label().is_empty()));
                slot_for_timer.set(slot);
                let mut tb = trigger_for_timer.borrow_mut();
                tb.select(&modbus_for_mod, slot.map(|_| idx), if slot.is_some() { spec } else { None });
                tb.update(std::time::Instant::now());
                ui.set_trig_slot(slot.map_or(0, |s| s as i32 + 1));
                ui.set_trig_label(spec.map_or("", |s| s.label).into());
                ui.set_trig_held(tb.is_high());
            }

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
            let extra = if app.wide().is_some() {
                match wide_for_timer.borrow_mut().frame(app.as_mut(), &app_name) {
                    Some(e) => app::SlintExtra::Screen(e),
                    None => app.slint_extra(),
                }
            } else {
                app.slint_extra()
            };
            let rove_dials: Option<Vec<(String, f32)>> = match &extra { app::SlintExtra::Rove(r) => Some(r.dials.iter().map(|d| (d.label.clone(), d.norm)).collect()), _ => None };
            apply_instrument_visual(&ui, extra);
            match rove_dials {
                Some(dials) => mod_sheet_frame(&ui, &mut mod_for_timer.borrow_mut(), &app_name, idx, &dials, &mut apps_ref, &modbus_for_mod, &mut gens_for_timer.borrow_mut()),
                None => { let mut m = mod_for_timer.borrow_mut(); if m.open { m.open = false; ui.set_mod_open(false); } }
            }
        }
    });

    ui.show().unwrap();
    if let Some(mode)=view_mode {
        if mode==ViewMode::Fullscreen {ui.window().set_fullscreen(true);}
        if let Some((w,h))=mode.size(&target_profile) {
            ui.window().set_size(slint::PhysicalSize::new(w,h));
            let size=ui.window().size();let scale=ui.window().scale_factor();
            println!("ROVE {} request {w}x{h} px; actual {}x{} px, scale {scale}",mode.name(),size.width,size.height);
            if size.width!=w || size.height!=h || (scale-mode.scale(&target_profile).unwrap()).abs()>0.01 {
                eprintln!("ROVE: host window manager/backend has not confirmed the requested physical size and scale");
            }
        }
    }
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
    set_model!(ui, get_live_pad_colors, set_live_pad_colors, colors);
    lights.update(pads);
}
