//! Independent mono AudioBus filter. UI coordinates map to normalized parameters;
//! DSP uses a smoothed topology-preserving state-variable filter.
use crate::{
    app::play_kit::{self as kit, KitConfig, Knob, Layer, PlayHost, PlayKit, Routes, Throw},
    app::{App, Input, SlintExtra},
    audio::AudioProcessor,
    audio_bus::{AudioBus, NO_SOURCE},
    display::FrameBuffer,
    mixer_bus::MixerBus,
    modbus::ModBus,
    apps::kids_kit::{self as kk, Size2},
    apps::monome_menu::{self as mm, Pal},
    paramlist::ParamList,
    spleen_fonts::SPLEEN_6X12,
    util::AtomicF32,
};
use embedded_graphics::{mono_font::MonoTextStyle, pixelcolor::Rgb565, prelude::*, text::Text};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};
const MODES: [&str; 3] = ["Low pass", "Band pass", "High pass"];
/// X (cutoff), Y (resonance), Z (drive) on a fresh start -- shared by
/// the constructor and the play view's reset.
const DEFAULT_XYZ: [f32; 3] = [0.65, 0.2, 0.1];

/// The play view's controls: the cube's three axes first, then wet,
/// the filter type and the on/bypass switch. Source stays in the menu.
const CONTROLS: [&str; 6] = ["Cutoff", "Resonance", "Drive", "Wet", "Filter type", "Filter on"];
const C_CUTOFF: usize = 0;
const C_RESONANCE: usize = 1;
const C_DRIVE: usize = 2;
const C_WET: usize = 3;
const C_MODE: usize = 4;
const C_ENABLED: usize = 5;

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "vector_filter",
        // The filter has never read the pads, so there's no native layer
        // to keep: an effect opens on Throws.
        layers: vec![Layer::Throws, Layer::Controls, Layer::Moments],
        hero: vec![[C_CUTOFF, C_RESONANCE], [C_DRIVE, C_WET]],
        browse: Some(C_MODE),
        // The stick *is* the cube's X/Y face: cutoff across, resonance up.
        // The left hand pushes Z (drive into the filter); the right
        // sweeps the cutoff open, theremin-style, on top of the stick.
        routes: Routes { stick_x: Some(C_CUTOFF), stick_y: Some(C_RESONANCE), hand_l: Some(C_DRIVE), hand_r: Some(C_CUTOFF) },
        throws: vec![
            Throw { control: C_CUTOFF, to: 1.0, label: "OPEN" },
            Throw { control: C_CUTOFF, to: 0.0, label: "CLOSE" },
            Throw { control: C_RESONANCE, to: 1.0, label: "SCREAM" },
            Throw { control: C_DRIVE, to: 1.0, label: "DRIVE" },
            Throw { control: C_WET, to: 0.0, label: "DRY" },
            Throw { control: C_MODE, to: 0.5, label: "BAND" },
            Throw { control: C_MODE, to: 1.0, label: "HIGH" },
            Throw { control: C_ENABLED, to: 0.0, label: "BYPASS" },
        ],
        midi_to_pads: false,
        own_expression: false,
    }
}

// --- Vector Filter's own palette for the embedded-graphics play column:
// phosphor cyan on deep navy, a vector-display look. ---
const VF_BG: Rgb565 = Rgb565::new(1, 4, 8);
const VF_INK: Rgb565 = Rgb565::new(24, 56, 30);
const VF_ACCENT: Rgb565 = Rgb565::new(5, 50, 28);
const VF_DIM: Rgb565 = Rgb565::new(9, 24, 17);
const VF_FAINT: Rgb565 = Rgb565::new(3, 9, 13);
struct Shared {
    xyz: [AtomicF32; 3],
    cv: [Arc<AtomicF32>; 3],
    /// CV into the dry/wet mix (added to the Wet knob).
    cv_mix: Arc<AtomicF32>,
    wet: AtomicF32,
    enabled: AtomicBool,
    mode: AtomicUsize,
    source: AtomicUsize,
    mix: Arc<AtomicF32>,
    ext: Arc<AtomicF32>,
    output: Arc<Mutex<Vec<f32>>>,
    wave: Mutex<Vec<f32>>,
}
pub struct VectorFilterApp {
    p: Arc<Shared>,
    bus: Arc<AudioBus>,
    own: usize,
    list: ParamList,
    nav: Arc<AtomicF32>,
    taken: bool,
    /// The shared play view (play_kit.rs).
    kit: PlayKit,
    /// A finger is down on the menu (one tap acts once, however many pointer events it sends).
    menu_down: bool,
    /// The finger on the menu is in the Slint panel's space (`PANEL`), not the 640 x 360 frame's.
    panel: bool,
    /// The bar row a finger is dragging, where the finger went down, whether it has moved, the row a tap
    /// may reset, and the double-tap detector.
    drag: Option<usize>,
    down_x: f32,
    moved: bool,
    tap_row: Option<usize>,
    dtap: crate::defaults::DoubleTap,
    /// The slide (`slide_kit`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
}

/// The slide's view of the filter: the play view's controls, then the source the menu picks.
struct SlideHost<'a>(&'a mut VectorFilterApp);

const C_SOURCE: usize = CONTROLS.len();

impl SlideHost<'_> {
    /// Every source the filter can listen to, none first (the list the menu cycles through).
    fn sources(&self) -> Vec<usize> {
        let a = &*self.0;
        let mut v = vec![NO_SOURCE];
        let mut cur = NO_SOURCE;
        for _ in 0..512 {
            cur = a.bus.cycle(cur, 1);
            if cur == NO_SOURCE {
                break;
            }
            if cur != a.own {
                v.push(cur);
            }
        }
        v
    }
}

impl PlayHost for SlideHost<'_> {
    fn kit_control_count(&self) -> usize {
        CONTROLS.len() + 1
    }
    fn kit_label(&self, i: usize) -> String {
        if i == C_SOURCE { "Source".into() } else { self.0.kit_label(i) }
    }
    fn kit_value(&self, i: usize) -> String {
        if i == C_SOURCE { self.0.bus.source_name(self.0.p.source.load(Ordering::Relaxed)) } else { self.0.kit_value(i) }
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        if i != C_SOURCE {
            return self.0.kit_norm(i);
        }
        let list = self.sources();
        let at = list.iter().position(|s| *s == self.0.p.source.load(Ordering::Relaxed)).unwrap_or(0);
        Some(if list.len() < 2 { 0.0 } else { at as f32 / (list.len() - 1) as f32 })
    }
    fn kit_stepped(&self, _i: usize) -> bool {
        _i == C_MODE || _i == C_ENABLED || _i == C_SOURCE
    }
    fn kit_steps(&self, i: usize) -> usize {
        match i {
            C_MODE => MODES.len(),
            C_ENABLED => 2,
            C_SOURCE => self.sources().len(),
            _ => 0,
        }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        if i == C_SOURCE {
            self.0.edit_row(0, delta);
        } else {
            self.0.kit_edit(i, delta);
        }
    }
    fn kit_reset(&mut self, i: usize) {
        if i == C_SOURCE {
            self.0.p.source.store(NO_SOURCE, Ordering::Relaxed);
        } else {
            self.0.kit_reset(i);
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        if i != C_SOURCE {
            return self.0.kit_set_norm(i, v);
        }
        let list = self.sources();
        let at = (v.clamp(0.0, 1.0) * (list.len().max(1) - 1) as f32).round() as usize;
        self.0.p.source.store(list[at.min(list.len() - 1)], Ordering::Relaxed);
    }
}

impl VectorFilterApp {
    /// What the slide's pictures read besides the controls: the response curve the filter really has, and the
    /// sources it could listen to (the one in use at 1.0).
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let p = self.xyz();
        let curve = response(p[0], p[1], p[2], self.p.mode.load(Ordering::Relaxed) % MODES.len()).iter().map(|v| v[1]).collect();
        let cur = self.p.source.load(Ordering::Relaxed);
        let mut meters = Vec::new();
        let mut at = NO_SOURCE;
        for _ in 0..512 {
            at = self.bus.cycle(at, 1);
            if at == NO_SOURCE {
                break;
            }
            if at != self.own {
                meters.push((self.bus.source_name(at), (at == cur) as u8 as f32));
            }
        }
        crate::ui_kit::slide_kit::Live { meters, curve, ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn PlayHost) -> R) -> R {
        f(&mut SlideHost(self))
    }

    /// One frame with the slide up: the play view as ever, with the knobs, shoulders and D-pad left to the slide.
    fn tick_slide(&mut self, input: &Input) {
        use crate::ui_kit::slide_kit::Slide;
        self.kit.menu = false;
        let stripped = Slide::strip(input);
        let mut play = std::mem::take(&mut self.kit);
        play.tick(self, &stripped);
        self.kit = play;
        if let Some(mut s) = self.slide.take() {
            s.tick(&mut SlideHost(self), input);
            self.slide = Some(s);
        }
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    pub fn new(
        bus: Arc<AudioBus>,
        mods: Arc<ModBus>,
        mixer: Arc<MixerBus>,
        nav: Arc<AtomicF32>,
    ) -> Self {
        let output = bus.register("Vector Filter");
        let own=bus.index_of("Vector Filter").unwrap();
        let (mix, ext) = mixer.register("Vector Filter", &mods);
        Self {
            p: Arc::new(Shared {
                xyz: DEFAULT_XYZ.map(AtomicF32::new),
                cv: [
                    mods.register("Vector Filter: Cutoff"),
                    mods.register("Vector Filter: Resonance"),
                    mods.register("Vector Filter: Drive"),
                ],
                cv_mix: mods.register("Vector Filter: Mix"),
                wet: AtomicF32::new(1.),
                enabled: AtomicBool::new(true),
                mode: AtomicUsize::new(0),
                source: AtomicUsize::new(NO_SOURCE),
                mix,
                ext,
                output,
                wave: Mutex::new(vec![0.; 64]),
            }),
            bus,
            own,
            list: ParamList::new(),
            nav,
            taken: false,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            menu_down: false,
            panel: false,
            drag: None,
            down_x: 0.,
            moved: false,
            tap_row: None,
            dtap: Default::default(),
            slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::vector_filter_slide::SPEC)),
        }
    }
    fn xyz(&self) -> [f32; 3] {
        std::array::from_fn(|i| (self.p.xyz[i].get() + self.p.cv[i].get()).clamp(0., 1.))
    }
    fn rows(&self) -> Vec<(String, String, bool)> {
        let p = self.xyz();
        vec![
            (
                "Source".into(),
                self.bus.source_name(self.p.source.load(Ordering::Relaxed)),
                false,
            ),
            (
                "X · Cutoff".into(),
                format!("{:.0} Hz", 40. * 400f32.powf(p[0])),
                false,
            ),
            (
                "Y · Resonance".into(),
                format!("Q {:.2}", 0.5 + 7.5 * p[1]),
                false,
            ),
            ("Z · Drive".into(), format!("{:.1}×", 1. + 7. * p[2]), false),
            (
                "Wet".into(),
                format!("{:.0}%", self.p.wet.get() * 100.),
                false,
            ),
            (
                "Filter type".into(),
                MODES[self.p.mode.load(Ordering::Relaxed)].into(),
                false,
            ),
            (
                "Filter".into(),
                if self.p.enabled.load(Ordering::Relaxed) { "on" } else { "bypassed" }.into(),
                false,
            ),
        ]
    }
    /// One menu row's knob-2 edit; the play view reuses it so both
    /// move each control in the same steps.
    fn edit_row(&mut self, row: usize, d: i32) {
        if d == 0 {
            return;
        }
        match row {
            0 => {
                let mut s = self.bus.cycle(self.p.source.load(Ordering::Relaxed), d.signum());
                if s == self.own {
                    s = self.bus.cycle(s, d.signum());
                }
                self.p.source.store(s, Ordering::Relaxed);
            }
            1..=3 => {
                let a = &self.p.xyz[row - 1];
                a.set((a.get() + d as f32 * 0.02).clamp(0., 1.));
            }
            4 => self
                .p
                .wet
                .set((self.p.wet.get() + d as f32 * 0.02).clamp(0., 1.)),
            5 => self.p.mode.store(
                (self.p.mode.load(Ordering::Relaxed) as i32 + d).rem_euclid(3) as usize,
                Ordering::Relaxed,
            ),
            // Right is on, left is bypassed: no toggling by accident.
            _ => self.p.enabled.store(d > 0, Ordering::Relaxed),
        }
    }
    fn knob(&self, i: usize) -> Knob<'_> {
        match i {
            C_CUTOFF | C_RESONANCE | C_DRIVE => Knob::F(&self.p.xyz[i], 0., 1.),
            C_WET => Knob::F(&self.p.wet, 0., 1.),
            C_ENABLED => Knob::B(&self.p.enabled),
            // The mode is an AtomicUsize, which Knob has no variant for;
            // see kit_norm / kit_set_norm.
            _ => Knob::None,
        }
    }
}
// ---- the menu: one plain list, one row per parameter, all seven rows on one page (frame pixels, 640 x 360) ----
//
// Rows, in order: Source, X Cutoff, Y Resonance, Z Drive, Wet, Filter type, Filter (on / bypassed). That is the
// old list plus the bypass switch, and it is the same order as `CONTROLS` after Source, so row `i + 1` is control
// `i`. Up/down moves the selection (wraps), left/right or the knob changes the selected value (2 % a click on a
// bar, accelerated by holding), pressing the knob puts the row back to its default. A tap selects a row, a tap or
// drag on a bar sets it, [-] [+] step it, two quick taps reset it. Nothing is hidden: no modes, no pages.

/// The menu wears the play screen's look (the Rove glass screen): near-black navy ground, glass cards with a thin rim,
/// one cyan accent, pale blue-white ink and a dimmer steel blue for labels. Contrast of every pair is tested (>= 4.5).
const MENU: Pal = Pal {
    bg: Rgb565::new(0, 1, 1),         // #04070f
    plate: Rgb565::new(1, 4, 3),      // #0b101e
    plate_hi: Rgb565::new(2, 9, 6),   // #102433, the focused card
    edge: Rgb565::new(4, 13, 10),     // #243650
    ink: Rgb565::new(26, 58, 31),     // #d6e8fa
    dim: Rgb565::new(16, 38, 23),     // #8799b9
    accent: Rgb565::new(9, 54, 31),   // #4dd8ff
    lit: Rgb565::new(9, 54, 31),
};
/// The "no source" / bypassed warning colour (amber), read on `bg` and on the plates.
const VF_WARN: Rgb565 = Rgb565::new(31, 46, 8);

const ROWS: usize = 7;
const R_SOURCE: usize = 0;
const R_TYPE: usize = 5;
const R_POWER: usize = 6;
const ROW_X: i32 = 8;
const ROW_W: i32 = 624;
const ROW_Y0: i32 = 34;
const ROW_PITCH: i32 = 39;
const ROW_H: i32 = 37;
const BAR_X: i32 = 340;
const BAR_W: i32 = 216;
const LABELS: [&str; ROWS] = ["SOURCE", "X  CUTOFF", "Y  RESONANCE", "Z  DRIVE", "WET", "FILTER TYPE", "FILTER"];
/// Where each bar's default sits (the notch drawn on it), by row 1..=4.
const BAR_DEFAULTS: [f32; 4] = [DEFAULT_XYZ[0], DEFAULT_XYZ[1], DEFAULT_XYZ[2], 1.0];

type R4 = (i32, i32, i32, i32);

/// Where the menu's touch zones are. Two spaces share one set of handlers: the 640 x 360 frame the hardware draws
/// (`FRAME`), and the simulator's Slint panel (`PANEL`, flavour_glass_vf_menu.slint) whose touches arrive in pixels from
/// the top-left of its first row, offset by `PANEL_X0` so the two are never confused.
#[derive(Clone, Copy)]
struct Geo {
    row: fn(usize) -> R4,
    bar: fn(usize) -> R4,
    step: fn(usize, bool) -> R4,
    ty: fn(usize, usize) -> R4,
    power: fn(usize, bool) -> R4,
    bar_x: i32,
    bar_w: i32,
}
const FRAME: Geo = Geo { row: row_rect, bar: bar_zone, step: step_zone, ty: type_zone, power: power_zone, bar_x: BAR_X, bar_w: BAR_W };

/// The panel's touches are `PANEL_X0 + x` (release stays -1, -1).
pub const PANEL_X0: f32 = 2000.0;
const P_ROW_W: i32 = 768;
const P_PITCH: i32 = 41;
const P_ROW_H: i32 = 37;
const P_BAR_X: i32 = 356;
const P_BAR_W: i32 = 300;
fn p_row(i: usize) -> R4 {
    (0, i as i32 * P_PITCH, P_ROW_W, P_ROW_H)
}
fn p_bar(i: usize) -> R4 {
    (P_BAR_X, p_row(i).1, P_BAR_W, P_ROW_H)
}
fn p_step(i: usize, plus: bool) -> R4 {
    (if plus { 720 } else { 668 }, p_row(i).1, 46, P_ROW_H)
}
fn p_type(i: usize, t: usize) -> R4 {
    (P_BAR_X + t as i32 * 104, p_row(i).1, 100, P_ROW_H)
}
fn p_power(i: usize, on: bool) -> R4 {
    (if on { P_BAR_X } else { P_BAR_X + 152 }, p_row(i).1, 148, P_ROW_H)
}
const PANEL: Geo = Geo { row: p_row, bar: p_bar, step: p_step, ty: p_type, power: p_power, bar_x: P_BAR_X, bar_w: P_BAR_W };

/// What a tap on a zone does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Select,
    Step(i32),
    /// Sets the row's 0..1 value from where along the bar the finger is (and keeps following a drag).
    Set,
    Type(usize),
    Power(bool),
}

#[derive(Clone, Copy, Debug)]
struct Zone {
    r: (i32, i32, i32, i32),
    row: usize,
    act: Do,
}

fn row_rect(i: usize) -> (i32, i32, i32, i32) {
    (ROW_X, ROW_Y0 + i as i32 * ROW_PITCH, ROW_W, ROW_H)
}
fn bar_zone(i: usize) -> (i32, i32, i32, i32) {
    (BAR_X, row_rect(i).1, BAR_W, ROW_H)
}
fn step_zone(i: usize, plus: bool) -> (i32, i32, i32, i32) {
    let y = row_rect(i).1;
    if plus { (596, y, 34, ROW_H) } else { (562, y, 32, ROW_H) }
}
fn type_zone(i: usize, t: usize) -> (i32, i32, i32, i32) {
    (BAR_X + t as i32 * 73, row_rect(i).1, 70, ROW_H)
}
fn power_zone(i: usize, on: bool) -> (i32, i32, i32, i32) {
    (if on { BAR_X } else { BAR_X + 110 }, row_rect(i).1, 106, ROW_H)
}

fn help_for(row: usize) -> &'static str {
    match row {
        0 => "SOURCE: the app whose sound gets filtered. With no source there is nothing to hear.",
        1 => "CUTOFF: where the filter starts to cut. Low is dark and muffled, high is open and bright.",
        2 => "RESONANCE: boosts the sound right at the cutoff. High values whistle and ring.",
        3 => "DRIVE: pushes the signal harder into the filter for warmth and grit.",
        4 => "WET: how much filtered sound you hear. 0% is the plain source, 100% is all filter.",
        5 => "TYPE: low pass keeps the lows, band pass a slice around the cutoff, high pass the highs.",
        _ => "FILTER: ON runs the sound through the filter, BYPASSED lets it pass untouched.",
    }
}

/// The response curve the graphs draw: the cutoff, the resonance peak, the mode's slope and a little drive.
fn response(cut: f32, res: f32, drive: f32, mode: usize) -> Vec<[f32; 2]> {
    (0..=120)
        .map(|i| {
            let x = i as f32 / 120.0;
            let d = x - cut;
            let peak = res * 0.85 * (-d * d * 90.0).exp();
            let base = match mode {
                0 => 1.0 / (1.0 + (d.max(0.0) * 9.0).powi(2)),
                2 => 1.0 / (1.0 + ((-d).max(0.0) * 9.0).powi(2)),
                _ => (-d * d * 30.0).exp(),
            };
            [x, (base * 0.6 + peak + drive * 0.15).clamp(0.0, 1.0)]
        })
        .collect()
}

impl VectorFilterApp {
    /// Every touch zone of the menu, from the same rectangles the drawing uses. Later zones sit on top.
    fn geo(&self) -> Geo {
        if self.panel { PANEL } else { FRAME }
    }

    fn menu_zones(&self) -> Vec<Zone> {
        let g = self.geo();
        let mut z = Vec::new();
        for row in 0..ROWS {
            z.push(Zone { r: (g.row)(row), row, act: Do::Select });
            match row {
                1..=4 => {
                    z.push(Zone { r: (g.bar)(row), row, act: Do::Set });
                    z.push(Zone { r: (g.step)(row, false), row, act: Do::Step(-1) });
                    z.push(Zone { r: (g.step)(row, true), row, act: Do::Step(1) });
                }
                R_TYPE => {
                    for t in 0..MODES.len() {
                        z.push(Zone { r: (g.ty)(row, t), row, act: Do::Type(t) });
                    }
                    z.push(Zone { r: (g.step)(row, false), row, act: Do::Step(-1) });
                    z.push(Zone { r: (g.step)(row, true), row, act: Do::Step(1) });
                }
                R_POWER => {
                    z.push(Zone { r: (g.power)(row, true), row, act: Do::Power(true) });
                    z.push(Zone { r: (g.power)(row, false), row, act: Do::Power(false) });
                    z.push(Zone { r: (g.step)(row, false), row, act: Do::Step(-1) });
                    z.push(Zone { r: (g.step)(row, true), row, act: Do::Step(1) });
                }
                _ => {
                    z.push(Zone { r: (g.step)(row, false), row, act: Do::Step(-1) });
                    z.push(Zone { r: (g.step)(row, true), row, act: Do::Step(1) });
                }
            }
        }
        z
    }

    /// A row's 0..1 bar position (rows 1..=4).
    fn bar_value(&self, row: usize) -> f32 {
        match row {
            1..=3 => self.p.xyz[row - 1].get(),
            _ => self.p.wet.get(),
        }
        .clamp(0., 1.)
    }

    fn set_from_x(&mut self, row: usize, x: f32) {
        let g = self.geo();
        let f = ((x - g.bar_x as f32) / g.bar_w as f32).clamp(0., 1.);
        match row {
            1..=3 => self.p.xyz[row - 1].set(f),
            4 => self.p.wet.set(f),
            _ => {}
        }
    }

    /// Puts menu row `row` back to where the app starts (the knob press and the double tap).
    fn reset_row_default(&mut self, row: usize) {
        match row {
            R_SOURCE => self.p.source.store(NO_SOURCE, Ordering::Relaxed),
            1..=3 => self.p.xyz[row - 1].set(DEFAULT_XYZ[row - 1]),
            4 => self.p.wet.set(1.),
            R_TYPE => self.p.mode.store(0, Ordering::Relaxed),
            _ => self.p.enabled.store(true, Ordering::Relaxed),
        }
    }

    /// A finger goes down on the menu, in frame pixels: selects the row under it and does what the zone says.
    fn menu_tap(&mut self, x: f32, y: f32) {
        let hit = self.menu_zones().into_iter().rev().find(|z| {
            let (zx, zy, zw, zh) = z.r;
            x >= zx as f32 && y >= zy as f32 && x < (zx + zw) as f32 && y < (zy + zh) as f32
        });
        let Some(z) = hit else { return };
        self.list.selected = z.row;
        self.tap_row = if matches!(z.act, Do::Step(_)) { None } else { Some(z.row) };
        match z.act {
            Do::Select => {}
            Do::Step(d) => self.edit_row(z.row, d),
            Do::Type(t) => self.p.mode.store(t.min(MODES.len() - 1), Ordering::Relaxed),
            Do::Power(on) => self.p.enabled.store(on, Ordering::Relaxed),
            Do::Set => {
                self.drag = Some(z.row);
                self.set_from_x(z.row, x);
            }
        }
    }

    /// The menu's pointer: down acts once, moves over a bar drag its value, up ends it; two quick taps that did not
    /// move reset the row they are on.
    fn menu_pointer(&mut self, x: f32, y: f32) {
        let panel = x >= PANEL_X0;
        let x = if panel { x - PANEL_X0 } else { x };
        if x < 0. || y < 0. {
            if self.menu_down {
                self.menu_down = false;
                self.drag = None;
                if self.moved {
                    self.dtap.clear();
                } else if let Some(row) = self.tap_row.take() {
                    if self.dtap.tap(row as u64, self.down_x, 0., std::time::Instant::now()) {
                        self.reset_row_default(row);
                    }
                }
            }
            return;
        }
        if !self.menu_down {
            self.menu_down = true;
            self.panel = panel;
            self.moved = false;
            self.down_x = x;
            self.tap_row = None;
            self.drag = None;
            self.menu_tap(x, y);
        } else {
            if (x - self.down_x).abs() > 10. {
                self.moved = true;
            }
            if let Some(row) = self.drag {
                self.set_from_x(row, x);
            }
        }
    }

    fn draw_menu(&mut self, f: &mut FrameBuffer) {
        let p = &MENU;
        let sel = self.list.selected.min(ROWS - 1);
        let enabled = self.p.enabled.load(Ordering::Relaxed);
        let src = self.p.source.load(Ordering::Relaxed);
        let mode = self.p.mode.load(Ordering::Relaxed).min(MODES.len() - 1);
        let xyz = self.xyz();
        let rows = self.rows();
        let wave = self.p.wave.lock().map(|w| w.clone()).unwrap_or_default();
        let peak = wave.iter().fold(0.0f32, |m, v| m.max(v.abs())).clamp(0.0, 1.0);
        let fill = kk::blend(p.plate, p.accent, 0.5);

        f.clear(p.bg).ok();
        // The play screen's header: "[ VECTOR FILTER ]" kicker in the accent, the filter type as the title.
        kk::text(f, "[ VECTOR FILTER ]", 12, 9, Size2::Medium, p.accent, -1);
        kk::text(f, MODES[mode], 168, 1, Size2::Large, if enabled { p.ink } else { p.dim }, -1);
        // A small picture of what is set (not touchable): the filled response with the cutoff marked, on a faint grid.
        let (gx, gy, gw, gh) = (330, 3, 190, 28);
        mm::cell(f, gx, gy, gw, gh, 5, p.plate, p.edge);
        let (x0, x1, top, base) = (gx + 6, gx + gw - 6, gy + 4, gy + gh - 4);
        for k in 1..6 {
            kk::rect(f, x0 + (x1 - x0) * k / 6, top, 1, base - top + 1, p.edge);
        }
        let curve = response(xyz[0], xyz[1], xyz[2], mode);
        let ys: Vec<i32> = (0..=(x1 - x0))
            .map(|cx| {
                let pt = &curve[(cx as usize * (curve.len() - 1)) / (x1 - x0) as usize];
                base - (pt[1] * (base - top) as f32) as i32
            })
            .collect();
        for (cx, y) in ys.iter().enumerate() {
            if enabled {
                kk::rect(f, x0 + cx as i32, *y, 1, base - *y + 1, fill);
            }
        }
        for (cx, w) in ys.windows(2).enumerate() {
            kk::line(f, x0 + cx as i32, w[0], x0 + cx as i32 + 1, w[1], 2, if enabled { p.lit } else { p.dim });
        }
        kk::rect(f, x0 + (xyz[0] * (x1 - x0) as f32) as i32, top - 1, 1, base - top + 2, p.ink);
        if src == NO_SOURCE {
            kk::text(f, "NO SOURCE", 630, 11, Size2::Small, VF_WARN, 1);
        } else {
            mm::cell(f, 526, 11, 102, 10, 4, p.bg, p.edge);
            kk::rect(f, 528, 13, ((98.0 * peak) as i32).max(2), 6, p.lit);
        }

        for (i, row) in rows.iter().enumerate().take(ROWS) {
            let (x, y, w, h) = row_rect(i);
            let on = sel == i;
            // A glass card; the focused one gets the accent rim and tick.
            mm::cell(f, x, y, w, h, 6, if on { p.plate_hi } else { p.plate }, if on { p.accent } else { p.edge });
            if on {
                kk::rect(f, x + 3, y + 6, 3, h - 12, p.accent);
            }
            // The glass dial: a ring of dots filled to the value (the bars' value, source set, the type's place, on or off).
            let frac = match i {
                R_SOURCE => if src == NO_SOURCE { 0.0 } else { 1.0 },
                1..=4 => self.bar_value(i),
                R_TYPE => (mode + 1) as f32 / MODES.len() as f32,
                _ => if enabled { 1.0 } else { 0.0 },
            };
            mm::led_ring(f, x + 20, y + h / 2, 9.0, frac, 14, 2, if on { p.accent } else { p.ink }, p.edge);
            kk::text(f, LABELS[i], x + 38, y + (h - 16) / 2, Size2::Medium, if on { p.accent } else { p.dim }, -1);
            let value = row.1.replace('\u{D7}', "x");
            let vy = y + (h - 32) / 2;
            let (mut ink, mut shown) = (p.ink, value.clone());
            match i {
                R_SOURCE if src == NO_SOURCE => {
                    ink = VF_WARN;
                    shown = "NONE".into();
                    kk::text(f, "CHOOSE ONE WITH < >", 230, y + (h - 12) / 2, Size2::Small, VF_WARN, -1);
                }
                R_SOURCE => shown = mm::fit(&value, 400, Size2::Large),
                R_POWER => {
                    shown = (if enabled { "ON" } else { "BYPASSED" }).into();
                    if !enabled {
                        ink = VF_WARN;
                    }
                }
                _ => {}
            }
            kk::text(f, &shown, 150, vy, Size2::Large, ink, -1);
            match i {
                1..=4 => {
                    // The play screen's slim bar: a thin track, the value filled in the accent, a notch at the default.
                    let v = self.bar_value(i);
                    let ty = y + (h - 6) / 2;
                    let fw = ((BAR_W as f32 * v) as i32).max(6);
                    kk::round_rect(f, BAR_X, ty, BAR_W, 6, 3, p.edge);
                    kk::round_rect(f, BAR_X, ty, fw, 6, 3, if on { p.accent } else { kk::blend(p.accent, p.plate, 0.35) });
                    if on {
                        kk::circle(f, BAR_X + fw - 3, ty + 3, 5, p.ink);
                    }
                    let d = BAR_X + ((BAR_W - 2) as f32 * BAR_DEFAULTS[i - 1]) as i32;
                    kk::rect(f, d, ty - 4, 2, 14, p.dim);
                }
                R_TYPE => {
                    for (t, name) in ["LOW", "BAND", "HIGH"].iter().enumerate() {
                        let (sx, sy, sw, sh) = type_zone(i, t);
                        let live = t == mode;
                        mm::cell(f, sx, sy + 4, sw, sh - 8, 5, if live { p.lit } else { p.plate_hi }, if live { p.lit } else { p.edge });
                        kk::text(f, name, sx + sw / 2, sy + (sh - 16) / 2, Size2::Medium, if live { p.bg } else { p.ink }, 0);
                    }
                }
                R_POWER => {
                    for (is_on, name) in [(true, "ON"), (false, "BYPASS")] {
                        let (sx, sy, sw, sh) = power_zone(i, is_on);
                        let live = is_on == enabled;
                        let col = if is_on { p.lit } else { VF_WARN };
                        mm::cell(f, sx, sy + 4, sw, sh - 8, 5, if live { col } else { p.plate_hi }, if live { col } else { p.edge });
                        kk::text(f, name, sx + sw / 2, sy + (sh - 16) / 2, Size2::Medium, if live { p.bg } else { p.ink }, 0);
                    }
                }
                _ => {}
            }
            // [-] [+] on the value rows, [<] [>] on the rest.
            for plus in [false, true] {
                let (bx, by, bw, bh) = step_zone(i, plus);
                if matches!(i, 1..=4) {
                    mm::step_button(f, bx, by + 4, bw, bh - 8, plus, p);
                } else {
                    mm::cell(f, bx, by + 4, bw, bh - 8, 4, p.plate_hi, p.edge);
                    kk::text(f, if plus { ">" } else { "<" }, bx + bw / 2, by + (bh - 16) / 2, Size2::Medium, p.ink, 0);
                }
            }
        }
        kk::text(f, &mm::fit(help_for(sel), 616, Size2::Small), 12, 309, Size2::Small, p.ink, -1);
        kk::text(f, "UP/DOWN: ROW   LEFT/RIGHT: VALUE   L1+SELECT: DEFAULT   R1: PLAY VIEW", 12, 325, Size2::Small, p.dim, -1);
        kk::text(f, "TOUCH: TAP A ROW TO SELECT   TAP OR DRAG A BAR TO SET   TWO TAPS: DEFAULT", 12, 341, Size2::Small, p.dim, -1);
    }
}

impl VectorFilterApp {
    /// What the simulator's menu panel shows (flavour_glass_vf_menu.slint): the play screen's HUD (kicker, filter type,
    /// output level) and the seven rows as the app really has them. The hardware's framebuffer menu (`draw_menu`) shows
    /// the same rows.
    fn menu_extra(&self) -> crate::app::VfMenuExtra {
        use crate::app::{VfMenuExtra, VfMenuRow};
        const NAMES: [&str; ROWS] = ["SOURCE", "X \u{B7} CUTOFF", "Y \u{B7} RESONANCE", "Z \u{B7} DRIVE", "WET", "FILTER TYPE", "FILTER"];
        let enabled = self.p.enabled.load(Ordering::Relaxed);
        let src = self.p.source.load(Ordering::Relaxed);
        let mode = self.p.mode.load(Ordering::Relaxed).min(MODES.len() - 1);
        let sel = self.list.selected.min(ROWS - 1);
        let wave = self.p.wave.lock().map(|w| w.clone()).unwrap_or_default();
        let peak = wave.iter().fold(0.0f32, |m, v| m.max(v.abs())).clamp(0.0, 1.0);
        let rows = self
            .rows()
            .into_iter()
            .take(ROWS)
            .enumerate()
            .map(|(i, (_, value, _))| {
                let (kind, norm, default_norm, warn, choice, value) = match i {
                    R_SOURCE if src == NO_SOURCE => (0, 0.0, 0.0, true, 0, "NONE".to_string()),
                    R_SOURCE => (0, 1.0, 0.0, false, 0, value),
                    1..=4 => (1, self.bar_value(i), BAR_DEFAULTS[i - 1], false, 0, value),
                    R_TYPE => (2, (mode + 1) as f32 / MODES.len() as f32, 0.0, false, mode as i32, value),
                    _ => (3, if enabled { 1.0 } else { 0.0 }, 0.0, !enabled, if enabled { 0 } else { 1 }, (if enabled { "ON" } else { "BYPASSED" }).to_string()),
                };
                VfMenuRow { label: NAMES[i].into(), value, kind, norm, default_norm, warn, choice }
            })
            .collect();
        VfMenuExtra {
            kicker: "VECTOR FILTER".into(),
            title: format!("{}{}", MODES[mode], if enabled { "" } else { " \u{B7} bypassed" }),
            level: peak,
            level_text: if enabled { "ON".into() } else { "BYPASS".into() },
            selected: sel as i32,
            rows,
            help: help_for(sel).into(),
            hint: "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RESETS \u{B7} TAP A ROW \u{B7} TWO TAPS RESET \u{B7} R1 PLAY VIEW".into(),
        }
    }
}

impl PlayHost for VectorFilterApp {
    fn kit_control_count(&self) -> usize {
        CONTROLS.len()
    }
    fn kit_label(&self, i: usize) -> String {
        CONTROLS[i % CONTROLS.len()].to_string()
    }
    fn kit_value(&self, i: usize) -> String {
        if i == C_ENABLED {
            (if self.p.enabled.load(Ordering::Relaxed) { "on" } else { "bypassed" }).into()
        } else {
            // rows() is Source then the same order as CONTROLS; it shows
            // knob + CV, i.e. what is actually heard.
            self.rows().get(i + 1).map(|r| r.1.clone()).unwrap_or_default()
        }
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        if i == C_MODE {
            Some((self.p.mode.load(Ordering::Relaxed) % MODES.len()) as f32 / (MODES.len() - 1) as f32)
        } else {
            self.knob(i).norm()
        }
    }
    fn kit_stepped(&self, i: usize) -> bool {
        i == C_MODE || self.knob(i).stepped()
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        match i {
            // The menu has no row for the switch; F3 toggles it there.
            C_ENABLED if delta != 0 => self.p.enabled.store(delta > 0, Ordering::Relaxed),
            C_ENABLED => {}
            _ => self.edit_row(i + 1, delta),
        }
    }
    fn kit_reset(&mut self, i: usize) {
        match i {
            C_CUTOFF | C_RESONANCE | C_DRIVE => self.p.xyz[i].set(DEFAULT_XYZ[i]),
            C_WET => self.p.wet.set(1.),
            C_MODE => self.p.mode.store(0, Ordering::Relaxed),
            C_ENABLED => self.p.enabled.store(true, Ordering::Relaxed),
            _ => {}
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        if i == C_MODE {
            let idx = (v.clamp(0., 1.) * (MODES.len() - 1) as f32).round() as usize;
            self.p.mode.store(idx, Ordering::Relaxed);
        } else {
            self.knob(i).set(v);
        }
    }
    fn kit_line(&self) -> String {
        if self.p.source.load(Ordering::Relaxed) == NO_SOURCE {
            "R1: pick a Source".into()
        } else if !self.p.enabled.load(Ordering::Relaxed) {
            "Bypassed".into()
        } else {
            let p = self.xyz();
            format!("{:.0} Hz  Q {:.1}", 40. * 400f32.powf(p[0]), 0.5 + 7.5 * p[1])
        }
    }
}
impl App for VectorFilterApp {
    /// What audio input `port` listens to now (`None`: no such port; `Some(None)`: nothing).
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| crate::audio_bus::source_opt(self.p.source.load(Ordering::Relaxed)))
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 { return false; }
        self.p.source.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        true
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
    crate::slide_app_hooks!();

    /// A double tap on a menu row: with the slide up the knobs are the slide's, so the row is put back exactly.
    fn reset_row(&mut self, row: usize) -> bool {
        if self.slide.is_none() || row >= ROWS {
            return false;
        }
        self.reset_row_default(row);
        true
    }

    fn tick(&mut self, i: &Input) {
        if self.slide.is_some() {
            self.tick_slide(i);
            return;
        }
        // The play view takes the knobs and D-pad first; in the menu
        // they pass straight through to the list.
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, i);
        self.kit = play;
        let i = &step.input;
        if !step.menu {
            return;
        }
        self.list.navigate_input(i, ROWS, self.nav.get() as i32);
        self.edit_row(self.list.selected, i.knob2);
        // Pressing the knob puts the selected row back to its default.
        if i.knob1_press {
            self.reset_row_default(self.list.selected);
        }
    }
    fn draw(&mut self, f: &mut FrameBuffer) {
        if !self.kit.menu {
            if let Some(col) = self.play_column() {
                let pal = kit::draw::Palette { bg: VF_BG, ink: VF_INK, accent: VF_ACCENT, dim: VF_DIM, faint: VF_FAINT };
                kit::draw::column(f, &col, 16, 40, 350, 285, pal);
                let dim = MonoTextStyle::new(&SPLEEN_6X12, VF_DIM);
                Text::new("L/R: cutoff / reso   U/D: type   R1: menu", Point::new(16, 340), dim).draw(f).ok();
            }
            return;
        }
        self.draw_menu(f);
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape;
        // The three axes are 0..1 knobs (cutoff 40 Hz..16 kHz, Q 0.5..8, drive 1..8x are their curves).
        let p = self.xyz();
        vec![
            RowShape::from_text(&self.bus.source_name(self.p.source.load(Ordering::Relaxed)), false),
            RowShape::Slider(p[0]), RowShape::Slider(p[1]), RowShape::Slider(p[2]),
            RowShape::Slider(self.p.wet.get().clamp(0.0, 1.0)),
            RowShape::choice(self.p.mode.load(Ordering::Relaxed), MODES.len()),
            RowShape::Toggle(self.p.enabled.load(Ordering::Relaxed)),
        ]
    }
    fn hint(&self) -> String {
        match self.play_column() {
            Some(col) => crate::app::hints::play(&col.layer).into(),
            None => "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RESETS \u{B7} R1 PLAY VIEW".into(),
        }
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        if self.kit.menu {
            self.menu_pointer(x, y);
            return;
        }
        if x >= 1000. {
            self.p.xyz[2].set((x - 1000.).clamp(0., 1.));
        } else {
            self.p.xyz[0].set(x.clamp(0., 1.));
            self.p.xyz[1].set(y.clamp(0., 1.));
        }
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if !self.kit.menu {
            // The Rove screen: the filter's response as set (cutoff, resonance,
            // the mode's shape), the cutoff in the accent, the output behind it.
            let xyz = self.xyz();
            let mode = self.p.mode.load(Ordering::Relaxed);
            let (cut, res, drive) = (xyz[0], xyz[1], xyz[2]);
            let curve = response(cut, res, drive, mode);
            let col = self.kit.column(self);
            let enabled = self.p.enabled.load(Ordering::Relaxed);
            let wave = self.p.wave.lock().unwrap().clone();
            let peak = wave.iter().fold(0.0f32, |m, v| m.max(v.abs())).clamp(0.0, 1.0);
            return SlintExtra::Rove(crate::app::RoveExtra {
                graph: 37,
                curve,
                curve_hi: [cut, -1.0],
                trace: wave,
                kicker: "VECTOR FILTER".into(),
                title: format!("{}{}", MODES[mode], if enabled { "" } else { " \u{B7} bypassed" }),
                layer: col.layer,
                tag_left: self.bus.source_name(self.p.source.load(Ordering::Relaxed)).to_uppercase(),
                tag_right: format!("CUT {:.0}% \u{B7} RES {:.0}% \u{B7} DRIVE {:.0}%", cut * 100.0, res * 100.0, drive * 100.0),
                dials: col.dials,
                footer: self.kit_line(),
                level: peak,
                level_text: if enabled { "ON".into() } else { "BYPASS".into() },
                ..Default::default()
            });
        }
        SlintExtra::VfMenu(self.menu_extra())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.p.enabled.load(Ordering::Relaxed) {
            "BYPASS"
        } else {
            "ENABLE"
        })
    }
    fn toggle_running(&mut self) {
        self.p.enabled.fetch_xor(true, Ordering::Relaxed);
    }
    fn needs_background_audio(&self) -> bool {
        self.p.source.load(Ordering::Relaxed) != NO_SOURCE
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Processor {
            p: self.p.clone(),
            bus: self.bus.clone(),
            input: Vec::with_capacity(4096),
            pre: vec![0.; 8192],
            state: [0.; 2],
            g: 0.1,
            k: 1.,
            drive: 1.,
            wet: 1.,
        }))
    }
}
struct Processor {
    p: Arc<Shared>,
    bus: Arc<AudioBus>,
    input: Vec<f32>,
    /// The filtered signal before the Mixer level: what the audio bus carries.
    pre: Vec<f32>,
    state: [f32; 2],
    g: f32,
    k: f32,
    drive: f32,
    wet: f32,
}
impl AudioProcessor for Processor {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.);
        if channels == 0 || !rate.is_finite() || rate < 1000. {
            return;
        }
        self.input.clear();
        if let Some(b) = self.bus.get(self.p.source.load(Ordering::Relaxed)) {
            if let Ok(b) = b.try_lock() {
                self.input.extend_from_slice(&b);
            }
        }
        let xyz: [f32; 3] =
            std::array::from_fn(|i| (self.p.xyz[i].get() + self.p.cv[i].get()).clamp(0., 1.));
        let tg = (std::f32::consts::PI * (40. * 400f32.powf(xyz[0])).min(rate * 0.45) / rate).tan();
        let tk = 1. / (0.5 + xyz[1] * 7.5);
        let td = 1. + 7. * xyz[2];
        let tw = if self.p.enabled.load(Ordering::Relaxed) {
            (self.p.wet.get() + self.p.cv_mix.get()).clamp(0., 1.)
        } else {
            0.
        };
        let gain = (self.p.mix.get() + self.p.ext.get()).clamp(0., 1.);
        let mode = self.p.mode.load(Ordering::Relaxed);
        let smooth = 1. - (-1. / (rate * 0.008)).exp();
        for (n, frame) in out.chunks_mut(channels).enumerate() {
            let dry = self
                .input
                .get(n)
                .copied()
                .filter(|x| x.is_finite())
                .unwrap_or(0.)
                .clamp(-4., 4.);
            self.g += smooth * (tg - self.g);
            self.k += smooth * (tk - self.k);
            self.drive += smooth * (td - self.drive);
            self.wet += smooth * (tw - self.wet);
            let v0 = (dry * self.drive).tanh();
            let a1 = 1. / (1. + self.g * (self.g + self.k));
            let v1 = a1 * (self.state[0] + self.g * (v0 - self.state[1]));
            let v2 = self.state[1] + self.g * v1;
            self.state = [2. * v1 - self.state[0], 2. * v2 - self.state[1]];
            let filtered = match mode {
                1 => v1,
                2 => v0 - self.k * v1 - v2,
                _ => v2,
            };
            let value = (dry * (1. - self.wet) + filtered * self.wet).clamp(-1., 1.);
            // The bus carries the filter before its Mixer level (as every app does), so a filter that
            // feeds another effect still passes audio when the insert pulls its Mixer level to 0.
            if let Some(slot) = self.pre.get_mut(n) {
                *slot = value;
            }
            frame.fill(value * gain);
        }
        if let Ok(mut b) = self.p.output.try_lock() {
            b.clear();
            let frames = (out.len() / channels).min(self.pre.len());
            b.extend_from_slice(&self.pre[..frames]);
        }
        if let Ok(mut w) = self.p.wave.try_lock() {
            for i in 0..w.len() {
                w[i] = out
                    .get((i * out.len() / w.len() / channels) * channels)
                    .copied()
                    .unwrap_or(0.);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (VectorFilterApp, Arc<Mutex<Vec<f32>>>) {
        let (mut a, input) = slide_fixture();
        a.slide = None;
        (a, input)
    }
    fn slide_fixture() -> (VectorFilterApp, Arc<Mutex<Vec<f32>>>) {
        let b = Arc::new(AudioBus::new());
        let input = b.register("fixture");
        (
            VectorFilterApp::new(
                b,
                Arc::new(ModBus::new()),
                Arc::new(MixerBus::new()),
                Arc::new(AtomicF32::new(1.)),
            ),
            input,
        )
    }
    fn in_menu() -> (VectorFilterApp, Arc<Mutex<Vec<f32>>>) {
        let (mut a, i) = fixture();
        a.kit.menu = true;
        (a, i)
    }
    fn tap(a: &mut VectorFilterApp, r: (i32, i32, i32, i32), fx: f32) {
        let (x, y) = ((r.0 as f32 + r.2 as f32 * fx), (r.1 + r.3 / 2) as f32);
        a.slint_pointer_pick(x, y);
        a.slint_pointer_pick(x + 1., y);
        a.slint_pointer_pick(-1., -1.);
    }
    fn step_input(rows: i32) -> Input {
        Input { navigation_steps: rows, ..Default::default() }
    }
    fn turn(n: i32) -> Input {
        Input { knob2: n, nav_x: n, ..Default::default() }
    }
    fn value(a: &VectorFilterApp, row: usize) -> String {
        a.slint_rows()[row].1.clone()
    }
    fn overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }
    /// A tap in the Slint panel's space: x from the panel's first row, y down the middle of the zone.
    fn ptap(a: &mut VectorFilterApp, r: (i32, i32, i32, i32), fx: f32) {
        let (x, y) = (PANEL_X0 + r.0 as f32 + r.2 as f32 * fx, (r.1 + r.3 / 2) as f32);
        a.slint_pointer_pick(x, y);
        a.slint_pointer_pick(x + 1., y);
        a.slint_pointer_pick(-1., -1.);
    }
    #[test]
    fn the_menu_is_a_glass_panel_fed_with_the_real_rows_and_the_play_screens_hud() {
        let (mut a, _) = in_menu();
        let SlintExtra::VfMenu(m) = a.slint_extra() else { panic!("the menu is the glass panel, not a picture") };
        assert_eq!(m.kicker, "VECTOR FILTER");
        assert_eq!(m.title, "Low pass", "the filter type is the title, as on the play screen");
        assert_eq!(m.level_text, "ON");
        let kinds: Vec<i32> = m.rows.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [0, 1, 1, 1, 1, 2, 3]);
        let real = a.slint_rows();
        for i in 1..=5 {
            assert_eq!(m.rows[i].value, real[i].1, "row {i} shows the value the app reads out");
        }
        assert_eq!((m.rows[0].value.as_str(), m.rows[0].warn), ("NONE", true), "no source is the amber state");
        assert!((m.rows[1].norm - a.bar_value(1)).abs() < 1e-6 && (m.rows[1].default_norm - DEFAULT_XYZ[0]).abs() < 1e-6);
        assert_eq!((m.rows[5].choice, m.rows[6].choice, m.rows[6].value.as_str()), (0, 0, "ON"));
        assert_eq!(m.help, help_for(0));
        a.tick(&step_input(2));
        a.p.mode.store(2, Ordering::Relaxed);
        a.p.enabled.store(false, Ordering::Relaxed);
        let SlintExtra::VfMenu(m) = a.slint_extra() else { panic!() };
        assert_eq!((m.selected, m.rows[5].choice, m.rows[6].choice, m.rows[6].warn), (2, 2, 1, true));
        assert_eq!((m.title.as_str(), m.level_text.as_str(), m.help.as_str()), ("High pass \u{B7} bypassed", "BYPASS", help_for(2)));
        a.kit.menu = false;
        assert!(matches!(a.slint_extra(), SlintExtra::Rove(_)), "the play view is still the Rove glass screen");
    }
    #[test]
    fn the_panels_zones_are_the_cards_it_draws_and_big_enough_to_touch() {
        let (mut a, _) = in_menu();
        a.panel = true;
        let zones = a.menu_zones();
        for row in 0..ROWS {
            assert!(zones.iter().any(|z| z.row == row), "row {row} has a touch zone");
            // The Slint file draws row i at y = 42 + 41 i with height 37, bar x 356 w 300, [-] 668 and [+] 720 (46 wide).
            assert_eq!(p_row(row), (0, 41 * row as i32, 768, 37));
        }
        assert_eq!((p_bar(1), p_step(1, false), p_step(1, true)), ((356, 41, 300, 37), (668, 41, 46, 37), (720, 41, 46, 37)));
        assert_eq!((p_type(R_TYPE, 2).0, p_type(R_TYPE, 2).2, p_power(R_POWER, false).0, p_power(R_POWER, false).2), (564, 100, 508, 148));
        for z in &zones {
            assert!(z.r.2 >= 36 && z.r.3 >= 36, "{z:?} is under 36 px, too small to touch");
            let r = p_row(z.row);
            assert!(z.r.0 >= r.0 && z.r.1 >= r.1 && z.r.0 + z.r.2 <= r.0 + r.2 && z.r.1 + z.r.3 <= r.1 + r.3, "{z:?} stays inside its row");
        }
        for i in 0..ROWS {
            for j in i + 1..ROWS {
                assert!(!overlap(p_row(i), p_row(j)), "rows {i} and {j} overlap");
            }
        }
        assert!(p_row(ROWS - 1).1 + P_ROW_H <= 7 * P_PITCH, "the rows end where the panel's touch surface does");
        for z in zones.iter().filter(|z| z.act != Do::Select) {
            for w in zones.iter().filter(|w| w.act != Do::Select && w.row == z.row && w.r != z.r) {
                assert!(!overlap(z.r, w.r), "{z:?} overlaps {w:?}");
            }
        }
    }
    #[test]
    fn touches_in_the_panel_do_what_touches_in_the_frame_do() {
        let (mut a, _) = in_menu();
        ptap(&mut a, p_bar(1), 0.25);
        assert!((a.p.xyz[0].get() - 0.25).abs() < 0.01, "cutoff {}", a.p.xyz[0].get());
        assert_eq!(a.list.selected, 1);
        ptap(&mut a, p_bar(4), 0.5);
        assert!((a.p.wet.get() - 0.5).abs() < 0.01, "wet {}", a.p.wet.get());
        // A drag follows the finger along the bar.
        let b = p_bar(2);
        a.slint_pointer_pick(PANEL_X0 + b.0 as f32 + 20., b.1 as f32 + 10.);
        a.slint_pointer_pick(PANEL_X0 + b.0 as f32 + 90., b.1 as f32 + 40.);
        a.slint_pointer_pick(PANEL_X0 + b.0 as f32 + 150., b.1 as f32 + 10.);
        assert!((a.p.xyz[1].get() - 0.5).abs() < 0.01, "follows to {}", a.p.xyz[1].get());
        a.slint_pointer_pick(-1., -1.);
        ptap(&mut a, p_type(R_TYPE, 2), 0.5);
        assert_eq!((a.p.mode.load(Ordering::Relaxed), a.list.selected), (2, R_TYPE));
        ptap(&mut a, p_power(R_POWER, false), 0.5);
        assert!(!a.p.enabled.load(Ordering::Relaxed));
        ptap(&mut a, p_power(R_POWER, true), 0.5);
        assert!(a.p.enabled.load(Ordering::Relaxed));
        a.p.xyz[2].set(0.5);
        ptap(&mut a, p_step(3, true), 0.5);
        assert!((a.p.xyz[2].get() - 0.52).abs() < 1e-5);
        ptap(&mut a, p_step(R_SOURCE, true), 0.5);
        assert_ne!(a.p.source.load(Ordering::Relaxed), NO_SOURCE, "[>] picks a source");
        // Two quick taps put a row back to its default.
        ptap(&mut a, p_bar(1), 0.9);
        ptap(&mut a, p_bar(1), 0.9);
        assert!((a.p.xyz[0].get() - DEFAULT_XYZ[0]).abs() < 1e-6, "double tap resets cutoff to {}", a.p.xyz[0].get());
        // The frame's space still works in the same app (the hardware menu and the older tests use it).
        tap(&mut a, bar_zone(1), 0.25);
        assert!((a.p.xyz[0].get() - 0.25).abs() < 0.03);
    }
    #[test]
    fn the_menu_is_one_list_of_seven_rows_in_the_old_order_and_the_saved_params_keep_theirs() {
        let (a, _) = in_menu();
        let rows: Vec<String> = a.slint_rows().into_iter().map(|r| r.0).collect();
        assert_eq!(rows, ["Source", "X \u{B7} Cutoff", "Y \u{B7} Resonance", "Z \u{B7} Drive", "Wet", "Filter type", "Filter"]);
        let shapes = a.slint_row_shapes();
        assert_eq!(shapes.len(), 7);
        assert!(matches!(shapes[6], crate::app::RowShape::Toggle(true)));
        let saved: Vec<String> = a.instance_params().into_iter().map(|p| p.label).collect();
        assert_eq!(saved, CONTROLS, "saved settings and modulation routes keep their ids and order");
        let zones = a.menu_zones();
        for row in 0..ROWS {
            assert!(zones.iter().any(|z| z.row == row), "row {row} has a touch zone");
        }
        for z in &zones {
            assert!(z.r.2 >= 31 && z.r.3 >= 31, "{z:?} is too small to touch (31 frame px is 37 px on the 800 x 480 panel)");
            assert!(z.r.0 >= 0 && z.r.1 >= 0 && z.r.0 + z.r.2 <= 640 && z.r.1 + z.r.3 <= 360, "{z:?} is on the panel");
            let r = row_rect(z.row);
            assert!(z.r.0 >= r.0 && z.r.1 >= r.1 && z.r.0 + z.r.2 <= r.0 + r.2 && z.r.1 + z.r.3 <= r.1 + r.3, "{z:?} stays inside its row");
        }
        for i in 0..ROWS {
            for j in i + 1..ROWS {
                assert!(!overlap(row_rect(i), row_rect(j)), "rows {i} and {j} overlap");
            }
        }
        // Zones of one row do not cover each other except a zone on the row itself.
        for z in zones.iter().filter(|z| z.act != Do::Select) {
            for w in zones.iter().filter(|w| w.act != Do::Select && w.row == z.row && w.r != z.r) {
                assert!(!overlap(z.r, w.r), "{z:?} overlaps {w:?}");
            }
        }
    }
    #[test]
    fn up_and_down_visit_every_row_in_order_and_wrap_round() {
        let (mut a, _) = in_menu();
        for k in 0..ROWS {
            assert_eq!(a.slint_selected(), k, "down reaches row {k} in order");
            a.tick(&step_input(1));
        }
        assert_eq!(a.slint_selected(), 0, "past the last row it wraps to the first");
        a.tick(&step_input(-1));
        assert_eq!(a.slint_selected(), ROWS - 1, "and up from the first goes to the last");
        for k in (0..ROWS - 1).rev() {
            a.tick(&step_input(-1));
            assert_eq!(a.slint_selected(), k);
        }
    }
    #[test]
    fn left_and_right_change_every_row_and_the_bars_stop_at_their_ends() {
        let (mut a, _) = in_menu();
        for row in 1..=4 {
            a.list.selected = row;
            a.p.wet.set(0.5);
            let before = value(&a, row);
            a.tick(&turn(1));
            assert_ne!(value(&a, row), before, "right changes row {row}");
            a.tick(&turn(-2));
            assert_ne!(value(&a, row), before, "left goes below where it was");
            a.tick(&turn(200));
            assert_eq!(a.bar_value(row), 1.0, "row {row} stops at the top");
            a.tick(&turn(-200));
            assert_eq!(a.bar_value(row), 0.0, "and at the bottom, no wrap");
        }
        // The filter type steps LP, BP, HP and comes round.
        a.list.selected = R_TYPE;
        assert_eq!(value(&a, R_TYPE), "Low pass");
        a.tick(&turn(1));
        assert_eq!(value(&a, R_TYPE), "Band pass");
        a.tick(&turn(1));
        assert_eq!(value(&a, R_TYPE), "High pass");
        a.tick(&turn(1));
        assert_eq!(value(&a, R_TYPE), "Low pass");
        a.tick(&turn(-1));
        assert_eq!(value(&a, R_TYPE), "High pass");
        // Right is on, left is bypassed, and neither flips it back.
        a.list.selected = R_POWER;
        a.tick(&turn(-1));
        assert_eq!(value(&a, R_POWER), "bypassed");
        a.tick(&turn(-1));
        assert_eq!(value(&a, R_POWER), "bypassed");
        a.tick(&turn(1));
        assert_eq!(value(&a, R_POWER), "on");
        // The source steps through what is on the bus, starting from none.
        a.list.selected = R_SOURCE;
        assert_eq!(value(&a, R_SOURCE), "none");
        a.tick(&turn(1));
        assert_ne!(a.p.source.load(Ordering::Relaxed), NO_SOURCE);
        a.tick(&turn(-1));
        assert_eq!(a.p.source.load(Ordering::Relaxed), NO_SOURCE);
    }
    #[test]
    fn pressing_the_knob_puts_the_selected_row_back_to_its_default_and_leaves_the_rest() {
        let (mut a, _) = in_menu();
        a.tick(&turn(1));
        for row in 1..=6 {
            a.list.selected = row;
            a.tick(&turn(if row == R_POWER { -1 } else { 7 }));
        }
        let moved: Vec<String> = (0..ROWS).map(|r| value(&a, r)).collect();
        a.list.selected = 2;
        a.tick(&Input { knob1_press: true, ..Default::default() });
        assert!((a.p.xyz[1].get() - DEFAULT_XYZ[1]).abs() < 1e-6, "resonance is back");
        for r in (0..ROWS).filter(|r| *r != 2) {
            assert_eq!(value(&a, r), moved[r], "row {r} was not touched");
        }
        for row in 0..ROWS {
            a.list.selected = row;
            a.tick(&Input { knob1_press: true, ..Default::default() });
        }
        assert_eq!(a.p.xyz.iter().map(|x| x.get()).collect::<Vec<_>>(), DEFAULT_XYZ);
        assert_eq!(a.p.wet.get(), 1.);
        assert_eq!(a.p.mode.load(Ordering::Relaxed), 0);
        assert!(a.p.enabled.load(Ordering::Relaxed));
        assert_eq!(a.p.source.load(Ordering::Relaxed), NO_SOURCE);
    }
    #[test]
    fn r1_opens_and_closes_the_menu_and_the_menu_keys_do_nothing_on_the_play_view() {
        let (mut a, _) = fixture();
        assert!(a.play_column().is_some());
        a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(a.play_column().is_none(), "R1 opens the list");
        a.tick(&step_input(3));
        assert_eq!(a.slint_selected(), 3);
        a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(a.play_column().is_some(), "R1 again is back on the play view");
        a.tick(&step_input(2));
        assert_eq!(a.slint_selected(), 3, "the play view does not move the list");
        assert!(crate::contract::hint_problems(&a.hint()).is_empty());
        a.kit.menu = true;
        assert!(a.hint().contains("SELECT RESETS") && crate::contract::hint_problems(&a.hint()).is_empty());
    }
    #[test]
    fn touch_selects_rows_sets_and_drags_bars_picks_types_and_resets_on_two_taps() {
        let (mut a, input) = in_menu();
        // A tap on a bar sets it and selects its row.
        tap(&mut a, bar_zone(1), 0.25);
        assert!((a.p.xyz[0].get() - 0.25).abs() < 0.03, "cutoff {}", a.p.xyz[0].get());
        assert_eq!(a.list.selected, 1);
        tap(&mut a, bar_zone(4), 1.0);
        assert!(a.p.wet.get() > 0.95);
        tap(&mut a, bar_zone(4), 0.0);
        assert!(a.p.wet.get() < 0.05);
        // A drag follows the finger and acts on the row it started on.
        let b = bar_zone(2);
        a.slint_pointer_pick(b.0 as f32 + 20., b.1 as f32 + 10.);
        a.slint_pointer_pick(b.0 as f32 + 100., b.1 as f32 + 60.);
        a.slint_pointer_pick(b.0 as f32 + 150., b.1 as f32 + 10.);
        assert!((a.p.xyz[1].get() - 150. / BAR_W as f32).abs() < 0.01, "follows to {}", a.p.xyz[1].get());
        a.slint_pointer_pick(-1., -1.);
        // A tap on a bar leaves everything else alone; the type row picks its segment, the filter row its side.
        tap(&mut a, type_zone(R_TYPE, 2), 0.5);
        assert_eq!(a.p.mode.load(Ordering::Relaxed), 2);
        assert_eq!(a.list.selected, R_TYPE);
        tap(&mut a, power_zone(R_POWER, false), 0.5);
        assert!(!a.p.enabled.load(Ordering::Relaxed));
        tap(&mut a, power_zone(R_POWER, true), 0.5);
        assert!(a.p.enabled.load(Ordering::Relaxed));
        // [-] [+] step by the knob's step; the source gets [<] [>].
        a.p.xyz[2].set(0.5);
        tap(&mut a, step_zone(3, true), 0.5);
        assert!((a.p.xyz[2].get() - 0.52).abs() < 1e-5);
        tap(&mut a, step_zone(3, false), 0.5);
        tap(&mut a, step_zone(3, false), 0.5);
        assert!((a.p.xyz[2].get() - 0.48).abs() < 1e-5, "quick taps on [-] step twice, they do not reset");
        drop(input);
        assert_eq!(a.p.source.load(Ordering::Relaxed), NO_SOURCE);
        tap(&mut a, step_zone(R_SOURCE, true), 0.5);
        assert_ne!(a.p.source.load(Ordering::Relaxed), NO_SOURCE, "[>] picks a source");
        // A tap on the plate only selects.
        let before = a.p.xyz[0].get();
        tap(&mut a, (row_rect(1).0 + 4, row_rect(1).1, 60, ROW_H), 0.5);
        assert_eq!((a.list.selected, a.p.xyz[0].get()), (1, before));
        // Two quick taps on a row put it back; a tap, a drag and a tap do not.
        tap(&mut a, bar_zone(1), 0.9);
        tap(&mut a, bar_zone(1), 0.9);
        assert!((a.p.xyz[0].get() - DEFAULT_XYZ[0]).abs() < 1e-6, "double tap resets cutoff to {}", a.p.xyz[0].get());
        tap(&mut a, bar_zone(1), 0.3);
        a.slint_pointer_pick(bar_zone(1).0 as f32 + 60., bar_zone(1).1 as f32 + 5.);
        a.slint_pointer_pick(bar_zone(1).0 as f32 + 160., bar_zone(1).1 as f32 + 5.);
        a.slint_pointer_pick(-1., -1.);
        tap(&mut a, bar_zone(1), 0.5);
        assert!((a.p.xyz[0].get() - 0.5).abs() < 0.03, "a drag between two taps breaks the pair");
        // A finger that stays down acts once.
        let before = a.p.mode.load(Ordering::Relaxed);
        let z = type_zone(R_TYPE, (before + 1) % 3);
        a.slint_pointer_pick(z.0 as f32 + 5., z.1 as f32 + 5.);
        a.slint_pointer_pick(z.0 as f32 + 6., z.1 as f32 + 5.);
        a.slint_pointer_pick(-1., -1.);
        assert_eq!(a.p.mode.load(Ordering::Relaxed), (before + 1) % 3);
    }
    #[test]
    fn the_menu_reads_at_4_5_to_1_draws_the_list_and_shows_the_live_state() {
        for (name, fg, bg) in MENU.text_pairs() {
            let c = mm::contrast(fg, bg);
            assert!(c >= 4.5, "{name}: {c:.2}");
        }
        for (name, fg, bg) in [("warn on bg", VF_WARN, MENU.bg), ("warn on plate", VF_WARN, MENU.plate), ("warn on plate_hi", VF_WARN, MENU.plate_hi), ("bg on warn", MENU.bg, VF_WARN), ("bg on accent", MENU.bg, MENU.accent)] {
            assert!(mm::contrast(fg, bg) >= 4.5, "{name}");
        }
        let (mut a, _) = in_menu();
        let mut fb = FrameBuffer::new();
        a.draw(&mut fb);
        let first = fb.buffer().to_vec();
        assert!(first.iter().filter(|p| **p != first[0]).count() > 8000);
        a.p.xyz[0].set(0.2);
        let mut fb2 = FrameBuffer::new();
        a.draw(&mut fb2);
        assert_ne!(first, fb2.buffer().to_vec(), "the bar and the little graph move with the cutoff");
        // Another selected row draws differently from this one (the highlight moves).
        a.list.selected = 5;
        let mut fb3 = FrameBuffer::new();
        a.draw(&mut fb3);
        assert_ne!(fb2.buffer().to_vec(), fb3.buffer().to_vec());
        assert!(matches!(a.slint_extra(), SlintExtra::VfMenu(_)), "the simulator shows the glass panel; `draw` is the hardware framebuffer");
        for row in 0..ROWS {
            assert!(!help_for(row).is_empty() && help_for(row).chars().count() <= 102, "row {row} help fits one line");
        }
    }
    #[test]
    fn the_menu_wears_the_play_screens_look_and_the_play_view_is_still_the_rove_glass_screen() {
        // The play view is the Rove screen with its glass dials (not a picture), pointed at in 0..1 and 1000 + z.
        let (mut a, _) = fixture();
        match a.slint_extra() {
            SlintExtra::Rove(r) => {
                assert_eq!(r.kicker, "VECTOR FILTER");
                assert_eq!(r.dials.len(), 4, "cutoff, resonance, drive, wet");
                assert!(!r.curve.is_empty());
            }
            _ => panic!("the play view is the Rove screen"),
        }
        a.slint_pointer_pick(0.25, 0.75);
        a.slint_pointer_pick(1000.5, 0.);
        assert_eq!((a.p.xyz[0].get(), a.p.xyz[1].get(), a.p.xyz[2].get()), (0.25, 0.75, 0.5));
        // The menu is drawn on the same ground: near-black navy, cyan accent, the kicker in the accent, glass cards.
        assert_eq!((MENU.bg.r(), MENU.bg.g(), MENU.bg.b()), (0, 1, 1));
        assert_eq!((MENU.accent.r(), MENU.accent.g(), MENU.accent.b()), (9, 54, 31));
        a.kit.menu = true;
        let mut fb = FrameBuffer::new();
        a.draw(&mut fb);
        let px = fb.buffer();
        let wide = |c: Rgb565| ((c.r() as u32) << 3) << 16 | ((c.g() as u32) << 2) << 8 | (c.b() as u32) << 3;
        let at = |x: usize, y: usize| px[y * 640 + x];
        assert_eq!(at(2, 2), wide(MENU.bg), "the ground is the play screen's");
        assert!(px.iter().any(|c| *c == wide(MENU.plate)), "glass cards");
        assert!(px.iter().any(|c| *c == wide(MENU.plate_hi)), "the focused card");
        assert!(px.iter().filter(|c| **c == wide(MENU.accent)).count() > 200, "the accent: kicker, rim, dials, bars");
        // The kicker sits where the play screen has its own.
        assert!((12..150).any(|x| (9..25).any(|y| at(x, y) == wide(MENU.accent))), "[ VECTOR FILTER ] in the accent");
        // No leftover of the old menu's colours.
        assert!(!px.iter().any(|c| *c == wide(VF_BG) || *c == wide(Rgb565::new(2, 8, 11))));
    }
    #[test]
    fn cube_controls_are_bounded_and_unpatched_is_silent() {
        let (mut a, _) = fixture();
        a.slint_pointer_pick(2., -1.);
        assert_eq!(a.xyz()[..2], [1., 0.]);
        a.slint_pointer_pick(1000.7, 0.);
        assert!((a.xyz()[2] - 0.7).abs() < 0.001);
        let mut p = a.audio_processor().unwrap();
        let mut out = [1.; 512];
        p.process(&mut out, 2, 48000.);
        assert!(out.iter().all(|x| *x == 0.));
    }
    #[test]
    fn cutoff_changes_audio_and_extreme_controls_stay_finite() {
        let (mut a, input) = fixture();
        // Drives the menu's Source row with knob 2.
        a.kit.menu = true;
        a.tick(&Input {
            knob2: 1,
            ..Default::default()
        });
        // Back on the play view: the cube face is the legacy pointer surface, the menu now has its own touch zones.
        a.kit.menu = false;
        let mut p = a.audio_processor().unwrap();
        let mut out = [0.; 512];
        let mut power = [0.; 2];
        for pass in 0..2 {
            a.slint_pointer_pick(pass as f32, 0.);
            for block in 0..100 {
                *input.lock().unwrap() = (0..256)
                    .map(|n| {
                        (std::f32::consts::TAU * 4000. * (n + block * 256) as f32 / 48000.).sin()
                            * 0.2
                    })
                    .collect();
                p.process(&mut out, 2, 48000.);
                assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.));
            }
            power[pass] = out.iter().map(|v| v * v).sum::<f32>();
        }
        assert!(power[1] > power[0] * 10.);
        a.slint_pointer_pick(1., 1.);
        a.slint_pointer_pick(1001., 0.);
        for _ in 0..100 {
            p.process(&mut out, 2, 48000.);
            assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.));
        }
    }
    #[test]
    fn a_filter_feeding_another_effect_still_passes_audio_when_its_mixer_level_is_zero() {
        // An insert pulls the source's Mixer level to 0; the audio bus carries every app before that level.
        let (mut a, input) = fixture();
        a.kit.menu = true;
        a.tick(&Input { knob2: 1, ..Default::default() });
        a.slint_pointer_pick(1., 0.);
        let mut p = a.audio_processor().unwrap();
        let mut out = [0.; 512];
        let mut heard = 0.0f32;
        let mut sent = 0.0f32;
        for block in 0..100 {
            *input.lock().unwrap() = (0..256).map(|n| (std::f32::consts::TAU * 400. * (n + block * 256) as f32 / 48000.).sin() * 0.3).collect();
            a.p.mix.set(0.);
            p.process(&mut out, 2, 48000.);
            heard = heard.max(out.iter().fold(0., |m, v| m.max(v.abs())));
            sent = sent.max(a.p.output.lock().unwrap().iter().fold(0., |m, v| m.max(v.abs())));
        }
        assert_eq!(heard, 0., "the mixer strip at 0 is silent in the mix");
        assert!(sent > 0.05, "but the next effect still hears the filter: {sent}");
        a.p.mix.set(1.);
        *input.lock().unwrap() = (0..256).map(|n| (n as f32 * 0.1).sin() * 0.3).collect();
        for _ in 0..50 { p.process(&mut out, 2, 48000.); }
        assert!(out.iter().any(|v| v.abs() > 0.01), "and at 1 it sounds");
    }
    fn pad(rank: usize) -> Input {
        Input { grid: std::array::from_fn(|k| k == kit::rank_pad(rank)), ..Default::default() }
    }
    #[test]
    fn opens_playable_knob1_is_cutoff_and_the_stick_is_the_xy_face() {
        let (mut a, _) = fixture();
        assert!(a.play_column().is_some(), "play view first");
        a.tick(&Input { knob1: 3, ..Default::default() });
        assert!((a.p.xyz[0].get() - 0.71).abs() < 1e-5, "knob 1 is cutoff, in the menu's 2% steps");
        a.tick(&Input { stick: [-1., 1.], ..Default::default() });
        assert!((a.p.xyz[0].get() - 0.21).abs() < 1e-5 && (a.p.xyz[1].get() - 0.7).abs() < 1e-5, "stick X/Y push cutoff/resonance");
        a.tick(&Input::default());
        assert!((a.p.xyz[0].get() - 0.71).abs() < 1e-5 && (a.p.xyz[1].get() - 0.2).abs() < 1e-5, "and let go back to the knobs");
        a.tick(&Input { navigation_steps: -1, ..Default::default() });
        assert_eq!(a.p.mode.load(Ordering::Relaxed), 1, "D-pad up steps the filter type");
        a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(a.play_column().is_none(), "R1 opens the full menu");
    }
    #[test]
    fn throws_hold_and_put_back_exactly() {
        let (mut a, _) = fixture();
        a.tick(&pad(2));
        assert_eq!(a.p.xyz[1].get(), 1., "SCREAM");
        a.tick(&Input::default());
        assert!((a.p.xyz[1].get() - 0.2).abs() < 1e-5);
        a.tick(&pad(6));
        assert_eq!(a.p.mode.load(Ordering::Relaxed), 2, "HIGH holds high pass");
        a.tick(&Input::default());
        assert_eq!(a.p.mode.load(Ordering::Relaxed), 0);
        a.tick(&pad(7));
        assert!(!a.p.enabled.load(Ordering::Relaxed), "BYPASS");
        a.tick(&Input::default());
        assert!(a.p.enabled.load(Ordering::Relaxed));
    }
}

/// Builds the app from the shared services (see `AppContext` and
/// registry.rs) -- the one entry point the app registry needs, so this
/// file can be dropped in or removed without editing anything else.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(crate::apps::vector_filter::VectorFilterApp::new(ctx.get(),ctx.get(),ctx.get(),ctx.named("nav_speed")))
}

/// A fresh app for the slide's tests, with a source to listen to.
#[cfg(test)]
pub fn slide_test_app() -> VectorFilterApp {
    let b = Arc::new(AudioBus::new());
    let _ = b.register("fixture");
    VectorFilterApp::new(b, Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AtomicF32::new(1.)))
}

/// Runs `f` on the slide's view of the app (tests).
#[cfg(test)]
pub fn slide_with(app: &mut VectorFilterApp, f: impl FnOnce(&mut dyn PlayHost)) {
    app.slide_with(f)
}
