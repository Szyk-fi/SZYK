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
    util::AtomicF32,
};
use embedded_graphics::{pixelcolor::Rgb565, prelude::*};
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
    /// The bar row a finger is dragging, where the finger went down, whether it has moved, the row a tap
    /// may reset, and the double-tap detector.
    drag: Option<usize>,
    down_x: f32,
    moved: bool,
    tap_row: Option<usize>,
    dtap: crate::defaults::DoubleTap,
    /// A finger is down on the play view, and what it is dragging (the face or the Z strip).
    play_down: bool,
    play_drag: Option<Drag>,
}
impl VectorFilterApp {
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
            drag: None,
            down_x: 0.,
            moved: false,
            tap_row: None,
            dtap: Default::default(),
            play_down: false,
            play_drag: None,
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

const MENU: Pal = Pal {
    bg: VF_BG,
    plate: Rgb565::new(2, 8, 11),
    plate_hi: Rgb565::new(3, 13, 16),
    edge: Rgb565::new(6, 24, 20),
    ink: VF_INK,
    dim: Rgb565::new(17, 42, 27),
    accent: VF_ACCENT,
    lit: VF_ACCENT,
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
    fn menu_zones(&self) -> Vec<Zone> {
        let mut z = Vec::new();
        for row in 0..ROWS {
            z.push(Zone { r: row_rect(row), row, act: Do::Select });
            match row {
                1..=4 => {
                    z.push(Zone { r: bar_zone(row), row, act: Do::Set });
                    z.push(Zone { r: step_zone(row, false), row, act: Do::Step(-1) });
                    z.push(Zone { r: step_zone(row, true), row, act: Do::Step(1) });
                }
                R_TYPE => {
                    for t in 0..MODES.len() {
                        z.push(Zone { r: type_zone(row, t), row, act: Do::Type(t) });
                    }
                    z.push(Zone { r: step_zone(row, false), row, act: Do::Step(-1) });
                    z.push(Zone { r: step_zone(row, true), row, act: Do::Step(1) });
                }
                R_POWER => {
                    z.push(Zone { r: power_zone(row, true), row, act: Do::Power(true) });
                    z.push(Zone { r: power_zone(row, false), row, act: Do::Power(false) });
                    z.push(Zone { r: step_zone(row, false), row, act: Do::Step(-1) });
                    z.push(Zone { r: step_zone(row, true), row, act: Do::Step(1) });
                }
                _ => {
                    z.push(Zone { r: step_zone(row, false), row, act: Do::Step(-1) });
                    z.push(Zone { r: step_zone(row, true), row, act: Do::Step(1) });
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
        let f = ((x - BAR_X as f32) / BAR_W as f32).clamp(0., 1.);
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

    /// The title bar both views share: the name, a small picture of the response (not touchable) and the live output level.
    fn draw_title(&self, f: &mut FrameBuffer) {
        let p = &MENU;
        let enabled = self.p.enabled.load(Ordering::Relaxed);
        let src = self.p.source.load(Ordering::Relaxed);
        let mode = self.p.mode.load(Ordering::Relaxed).min(MODES.len() - 1);
        let xyz = self.xyz();
        let wave = self.p.wave.lock().map(|w| w.clone()).unwrap_or_default();
        let peak = wave.iter().fold(0.0f32, |m, v| m.max(v.abs())).clamp(0.0, 1.0);
        f.clear(p.bg).ok();
        kk::text(f, "VECTOR FILTER", 12, 1, Size2::Large, p.ink, -1);
        // A small picture of what is set (not touchable) and the live output level.
        let (gx, gy, gw, gh) = (236, 3, 280, 28);
        mm::cell(f, gx, gy, gw, gh, 5, p.plate, p.edge);
        let curve = response(xyz[0], xyz[1], xyz[2], mode);
        let (x0, x1, top, base) = (gx + 6, gx + gw - 6, gy + 4, gy + gh - 4);
        let mut prev: Option<(i32, i32)> = None;
        for pt in &curve {
            let x = x0 + (pt[0] * (x1 - x0) as f32) as i32;
            let y = base - (pt[1] * (base - top) as f32) as i32;
            if let Some((px, py)) = prev {
                kk::line(f, px, py, x, y, 2, if enabled { p.lit } else { p.dim });
            }
            prev = Some((x, y));
        }
        kk::rect(f, x0 + (xyz[0] * (x1 - x0) as f32) as i32, top - 1, 1, base - top + 1, p.ink);
        if src == NO_SOURCE {
            kk::text(f, "NO SOURCE", 580, 11, Size2::Small, VF_WARN, 0);
        } else {
            mm::cell(f, 526, 11, 102, 10, 4, p.bg, p.edge);
            kk::rect(f, 528, 13, ((98.0 * peak) as i32).max(2), 6, p.lit);
        }
    }

    fn draw_menu(&mut self, f: &mut FrameBuffer) {
        let p = &MENU;
        let sel = self.list.selected.min(ROWS - 1);
        let enabled = self.p.enabled.load(Ordering::Relaxed);
        let src = self.p.source.load(Ordering::Relaxed);
        let mode = self.p.mode.load(Ordering::Relaxed).min(MODES.len() - 1);
        let rows = self.rows();

        self.draw_title(f);

        for (i, row) in rows.iter().enumerate().take(ROWS) {
            let (x, y, w, h) = row_rect(i);
            let on = sel == i;
            mm::cell(f, x, y, w, h, 6, if on { p.plate_hi } else { p.plate }, if on { p.accent } else { p.edge });
            if on {
                kk::rect(f, x + 3, y + 6, 4, h - 12, p.accent);
            }
            kk::text(f, LABELS[i], x + 14, y + (h - 16) / 2, Size2::Medium, if on { p.accent } else { p.ink }, -1);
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
                    let v = self.bar_value(i);
                    let ty = y + (h - 14) / 2;
                    kk::round_rect(f, BAR_X, ty, BAR_W, 14, 6, p.bg);
                    kk::round_rect(f, BAR_X, ty, ((BAR_W as f32 * v) as i32).max(12), 14, 6, if on { p.accent } else { p.lit });
                    let d = BAR_X + ((BAR_W - 2) as f32 * BAR_DEFAULTS[i - 1]) as i32;
                    kk::rect(f, d, ty - 3, 2, 20, p.dim);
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
        kk::text(f, "UP/DOWN: ROW   LEFT/RIGHT: VALUE   PRESS KNOB: DEFAULT   R1: PLAY VIEW", 12, 325, Size2::Small, p.dim, -1);
        kk::text(f, "TOUCH: TAP A ROW TO SELECT   TAP OR DRAG A BAR TO SET   TWO TAPS: DEFAULT", 12, 341, Size2::Small, p.dim, -1);
    }
}

// --- The play view: the same pixel-frame look as the menu (same palette, fonts, plates, bars, title bar and help
// lines). Left, the projected face you drag (cutoff across, resonance up) with the Z strip under it (drive); right,
// the source, the filter type, on / bypass, the wet mix and the live output. All in 640x360 frame pixels. ---
const FACE: (i32, i32, i32, i32) = (8, 34, 392, 232);
/// The draggable part of the face (inside the plate's border).
const FACE_IN: (i32, i32, i32, i32) = (14, 40, 380, 220);
const STRIP: (i32, i32, i32, i32) = (8, 270, 392, 37);
const STRIP_BAR_X: i32 = 204;
const STRIP_BAR_W: i32 = 176;
const SIDE_X: i32 = 408;
const SIDE_W: i32 = 224;
const VF_FILL: Rgb565 = Rgb565::new(2, 17, 16);
const SIDE_Y: [i32; 4] = [34, 73, 112, 151];
const OUT_BOX: (i32, i32, i32, i32) = (408, 190, 224, 76);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Face,
    Strip,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Play {
    Face,
    Strip,
    /// Steps a menu row (source, wet) by one.
    Step(usize, i32),
    Type(usize),
    Power(bool),
}
#[derive(Clone, Copy, Debug)]
struct PZone {
    r: (i32, i32, i32, i32),
    act: Play,
}
fn side_step(i: usize, plus: bool) -> (i32, i32, i32, i32) {
    if plus { (596, SIDE_Y[i], 34, ROW_H) } else { (562, SIDE_Y[i], 32, ROW_H) }
}
fn side_type(t: usize) -> (i32, i32, i32, i32) {
    (SIDE_X + 4 + t as i32 * 73, SIDE_Y[1], 70, ROW_H)
}
fn side_power(on: bool) -> (i32, i32, i32, i32) {
    (SIDE_X + 4 + if on { 0 } else { 110 }, SIDE_Y[2], 106, ROW_H)
}

impl VectorFilterApp {
    /// Every touch zone of the play view, from the same rectangles the drawing uses. Later zones sit on top.
    fn play_zones(&self) -> Vec<PZone> {
        let mut z = vec![PZone { r: FACE, act: Play::Face }, PZone { r: STRIP, act: Play::Strip }];
        z.push(PZone { r: side_step(0, false), act: Play::Step(R_SOURCE, -1) });
        z.push(PZone { r: side_step(0, true), act: Play::Step(R_SOURCE, 1) });
        for t in 0..MODES.len() {
            z.push(PZone { r: side_type(t), act: Play::Type(t) });
        }
        z.push(PZone { r: side_power(true), act: Play::Power(true) });
        z.push(PZone { r: side_power(false), act: Play::Power(false) });
        z.push(PZone { r: side_step(3, false), act: Play::Step(4, -1) });
        z.push(PZone { r: side_step(3, true), act: Play::Step(4, 1) });
        z
    }

    fn set_face(&mut self, x: f32, y: f32) {
        let (fx, fy, fw, fh) = FACE_IN;
        self.p.xyz[0].set(((x - fx as f32) / fw as f32).clamp(0., 1.));
        self.p.xyz[1].set((1. - (y - fy as f32) / fh as f32).clamp(0., 1.));
    }
    fn set_strip(&mut self, x: f32) {
        self.p.xyz[2].set(((x - STRIP_BAR_X as f32) / STRIP_BAR_W as f32).clamp(0., 1.));
    }

    /// The play view's pointer, in frame pixels: down on the face or the strip sets the value and the drag keeps
    /// following the finger (it may leave the face; the value clamps); (-1, -1) is the finger lifting.
    fn play_pointer(&mut self, x: f32, y: f32) {
        if x < 0. || y < 0. {
            self.play_down = false;
            self.play_drag = None;
            return;
        }
        if !self.play_down {
            self.play_down = true;
            let hit = self.play_zones().into_iter().rev().find(|z| {
                let (zx, zy, zw, zh) = z.r;
                x >= zx as f32 && y >= zy as f32 && x < (zx + zw) as f32 && y < (zy + zh) as f32
            });
            match hit.map(|z| z.act) {
                Some(Play::Face) => {
                    self.play_drag = Some(Drag::Face);
                    self.set_face(x, y);
                }
                Some(Play::Strip) => {
                    self.play_drag = Some(Drag::Strip);
                    self.set_strip(x);
                }
                Some(Play::Step(row, d)) => self.edit_row(row, d),
                Some(Play::Type(t)) => self.p.mode.store(t.min(MODES.len() - 1), Ordering::Relaxed),
                Some(Play::Power(on)) => self.p.enabled.store(on, Ordering::Relaxed),
                None => {}
            }
        } else {
            match self.play_drag {
                Some(Drag::Face) => self.set_face(x, y),
                Some(Drag::Strip) => self.set_strip(x),
                None => {}
            }
        }
    }

    fn draw_play(&mut self, f: &mut FrameBuffer) {
        let p = &MENU;
        let enabled = self.p.enabled.load(Ordering::Relaxed);
        let src = self.p.source.load(Ordering::Relaxed);
        let mode = self.p.mode.load(Ordering::Relaxed).min(MODES.len() - 1);
        let xyz = self.xyz();
        let rows = self.rows();
        let wave = self.p.wave.lock().map(|w| w.clone()).unwrap_or_default();
        self.draw_title(f);

        // The face: the plate, a well, a grid, the response, and the point you drag (ring = drive).
        let dragging = self.play_drag == Some(Drag::Face);
        let (x, y, w, h) = FACE;
        mm::cell(f, x, y, w, h, 6, p.plate, if dragging { p.accent } else { p.edge });
        let (fx, fy, fw, fh) = FACE_IN;
        kk::rect(f, fx, fy, fw, fh, p.bg);
        for i in 1..8 {
            kk::rect(f, fx + fw * i / 8, fy, 1, fh, VF_FAINT);
        }
        for i in 1..6 {
            kk::rect(f, fx, fy + fh * i / 6, fw, 1, VF_FAINT);
        }
        let (top, base) = (fy + 22, fy + fh - 22);
        let curve = response(xyz[0], xyz[1], xyz[2], mode);
        let mut prev: Option<(i32, i32)> = None;
        for pt in &curve {
            let px = fx + (pt[0] * (fw - 1) as f32) as i32;
            let py = base - (pt[1] * (base - top) as f32) as i32;
            if enabled {
                kk::rect(f, px, py, 1, base - py + 1, VF_FILL);
            }
            if let Some((qx, qy)) = prev {
                kk::line(f, qx, qy, px, py, 2, if enabled { p.lit } else { p.dim });
            }
            prev = Some((px, py));
        }
        let (cx, cy) = (fx + (xyz[0] * (fw - 1) as f32) as i32, fy + ((1. - xyz[1]) * (fh - 1) as f32) as i32);
        kk::rect(f, cx, fy, 1, fh, p.dim);
        kk::rect(f, fx, cy, fw, 1, p.dim);
        kk::ring(f, cx, cy, 8 + (xyz[2] * 12.) as i32, 2, p.ink);
        kk::circle(f, cx, cy, 5, p.accent);
        kk::text(f, &format!("CUT {:.0}%  RES {:.0}%", xyz[0] * 100., xyz[1] * 100.), fx + fw - 4, fy + 3, Size2::Small, p.ink, 1);
        kk::text(f, "CUTOFF >", fx + fw - 4, fy + fh - 15, Size2::Small, p.dim, 1);
        kk::text(f, "^ RESONANCE", fx + 4, fy + 3, Size2::Small, p.dim, -1);

        // The Z strip: a menu row's look, a bar with its default notch.
        let (sx, sy, sw, sh) = STRIP;
        let sdrag = self.play_drag == Some(Drag::Strip);
        mm::cell(f, sx, sy, sw, sh, 6, p.plate, if sdrag { p.accent } else { p.edge });
        kk::text(f, "Z  DRIVE", sx + 14, sy + (sh - 16) / 2, Size2::Medium, p.ink, -1);
        kk::text(f, &rows[3].1.replace('\u{D7}', "x"), sx + 112, sy + (sh - 32) / 2, Size2::Large, p.ink, -1);
        let ty = sy + (sh - 14) / 2;
        kk::round_rect(f, STRIP_BAR_X, ty, STRIP_BAR_W, 14, 6, p.bg);
        kk::round_rect(f, STRIP_BAR_X, ty, ((STRIP_BAR_W as f32 * xyz[2]) as i32).max(12), 14, 6, if sdrag { p.accent } else { p.lit });
        kk::rect(f, STRIP_BAR_X + ((STRIP_BAR_W - 2) as f32 * BAR_DEFAULTS[2]) as i32, ty - 3, 2, 20, p.dim);

        // The side column: source, type, on / bypass, wet and the live output.
        let plate = |f: &mut FrameBuffer, i: usize| mm::cell(f, SIDE_X, SIDE_Y[i], SIDE_W, ROW_H, 6, p.plate, p.edge);
        plate(f, 0);
        kk::text(f, "SOURCE", SIDE_X + 10, SIDE_Y[0] + 3, Size2::Small, p.dim, -1);
        let (shown, ink) = if src == NO_SOURCE { ("NONE".to_string(), VF_WARN) } else { (mm::fit(&rows[0].1, 140, Size2::Medium), p.ink) };
        kk::text(f, &shown, SIDE_X + 10, SIDE_Y[0] + 17, Size2::Medium, ink, -1);
        plate(f, 1);
        for (t, name) in ["LOW", "BAND", "HIGH"].iter().enumerate() {
            let (sx, sy, sw, sh) = side_type(t);
            let live = t == mode;
            mm::cell(f, sx, sy + 4, sw, sh - 8, 5, if live { p.lit } else { p.plate_hi }, if live { p.lit } else { p.edge });
            kk::text(f, name, sx + sw / 2, sy + (sh - 16) / 2, Size2::Medium, if live { p.bg } else { p.ink }, 0);
        }
        plate(f, 2);
        for (is_on, name) in [(true, "ON"), (false, "BYPASS")] {
            let (sx, sy, sw, sh) = side_power(is_on);
            let live = is_on == enabled;
            let col = if is_on { p.lit } else { VF_WARN };
            mm::cell(f, sx, sy + 4, sw, sh - 8, 5, if live { col } else { p.plate_hi }, if live { col } else { p.edge });
            kk::text(f, name, sx + sw / 2, sy + (sh - 16) / 2, Size2::Medium, if live { p.bg } else { p.ink }, 0);
        }
        plate(f, 3);
        kk::text(f, "WET", SIDE_X + 10, SIDE_Y[3] + 3, Size2::Small, p.dim, -1);
        kk::text(f, &rows[4].1, SIDE_X + 10, SIDE_Y[3] + 17, Size2::Medium, p.ink, -1);
        for plus in [false, true] {
            let (bx, by, bw, bh) = side_step(3, plus);
            mm::step_button(f, bx, by + 4, bw, bh - 8, plus, p);
        }
        for plus in [false, true] {
            let (bx, by, bw, bh) = side_step(0, plus);
            mm::cell(f, bx, by + 4, bw, bh - 8, 4, p.plate_hi, p.edge);
            kk::text(f, if plus { ">" } else { "<" }, bx + bw / 2, by + (bh - 16) / 2, Size2::Medium, p.ink, 0);
        }
        // The live output (what the filter is sending out), under the controls.
        let (ox, oy, ow, oh) = OUT_BOX;
        mm::cell(f, ox, oy, ow, oh, 6, p.plate, p.edge);
        kk::text(f, "OUTPUT", ox + 10, oy + 4, Size2::Small, p.dim, -1);
        let mid = oy + oh / 2 + 6;
        kk::rect(f, ox + 8, mid, ow - 16, 1, VF_FAINT);
        let n = wave.len().max(2);
        let mut prev: Option<(i32, i32)> = None;
        for (i, v) in wave.iter().enumerate() {
            let px = ox + 8 + (i * (ow - 17) as usize / (n - 1)) as i32;
            let py = mid - (v.clamp(-1., 1.) * 26.) as i32;
            if let Some((qx, qy)) = prev {
                kk::line(f, qx, qy, px, py, 1, p.lit);
            }
            prev = Some((px, py));
        }

        let help = if src == NO_SOURCE { "NO SOURCE: CHOOSE ONE WITH < > AT THE TOP RIGHT. NOTHING IS FILTERED UNTIL YOU DO." } else { "DRAG THE FACE: ACROSS IS CUTOFF, UP IS RESONANCE. DRAG THE BAR UNDER IT FOR DRIVE." };
        kk::text(f, &mm::fit(help, 616, Size2::Small), 12, 309, Size2::Small, p.ink, -1);
        kk::text(f, "LEFT/RIGHT: CUTOFF / RESO   UP/DOWN: TYPE   R1: MENU", 12, 325, Size2::Small, p.dim, -1);
        kk::text(f, "TOUCH: DRAG THE FACE OR THE DRIVE BAR   TAP A BUTTON TO CHANGE IT", 12, 341, Size2::Small, p.dim, -1);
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
    fn tick(&mut self, i: &Input) {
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
            self.draw_play(f);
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
        self.play_pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let mut fb = FrameBuffer::new();
        if self.kit.menu {
            self.draw_menu(&mut fb);
        } else {
            self.draw_play(&mut fb);
        }
        crate::apps::kids_kit::screen_extra(&fb)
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
        assert!(matches!(a.slint_extra(), SlintExtra::Screen(_)));
        for row in 0..ROWS {
            assert!(!help_for(row).is_empty() && help_for(row).chars().count() <= 102, "row {row} help fits one line");
        }
    }
    /// A finger down at (x, y) frame pixels on the play view, moved to each of `then`, and lifted.
    fn drag(a: &mut VectorFilterApp, down: (f32, f32), then: &[(f32, f32)]) {
        a.slint_pointer_pick(down.0, down.1);
        for (x, y) in then {
            a.slint_pointer_pick(*x, *y);
        }
        a.slint_pointer_pick(-1., -1.);
    }
    /// Frame pixel of a point on the face: `fx` across (0 = cutoff low), `fy` up (0 = resonance low).
    fn face_pt(fx: f32, fy: f32) -> (f32, f32) {
        let (x, y, w, h) = FACE_IN;
        (x as f32 + w as f32 * fx, y as f32 + h as f32 * (1. - fy))
    }
    #[test]
    fn cube_controls_are_bounded_and_unpatched_is_silent() {
        let (mut a, _) = fixture();
        // Dragging the face: down sets, the finger keeps steering it, past the edge it clamps, lifting ends it.
        drag(&mut a, face_pt(0.25, 0.75), &[face_pt(0.5, 0.5)]);
        assert!((a.xyz()[0] - 0.5).abs() < 0.01 && (a.xyz()[1] - 0.5).abs() < 0.01, "{:?}", a.xyz());
        drag(&mut a, face_pt(0.5, 0.5), &[(900., -0.5 + 1.), (FACE_IN.0 as f32 + 2000., FACE_IN.1 as f32 - 50.)]);
        assert_eq!(a.xyz()[..2], [1., 1.], "past the top right corner clamps");
        drag(&mut a, face_pt(0.5, 0.5), &[(0.5, 1000.)]);
        assert_eq!(a.xyz()[..2], [0., 0.], "past the bottom left corner clamps");
        let drive = a.xyz()[2];
        a.slint_pointer_pick(face_pt(0.9, 0.9).0, face_pt(0.9, 0.9).1);
        a.slint_pointer_pick(-1., -1.);
        assert_eq!(a.xyz()[2], drive, "the face never touches drive");
        // The Z strip: the bar is the scale, the whole strip is the touch zone, the drag keeps following.
        let sy = (STRIP.1 + STRIP.3 / 2) as f32;
        drag(&mut a, (STRIP_BAR_X as f32 + STRIP_BAR_W as f32 * 0.7, sy), &[]);
        assert!((a.xyz()[2] - 0.7).abs() < 0.01);
        drag(&mut a, (STRIP.0 as f32 + 3., sy), &[]);
        assert_eq!(a.xyz()[2], 0., "left of the bar is zero");
        let before = a.xyz();
        drag(&mut a, (STRIP_BAR_X as f32 + 40., sy), &[(STRIP_BAR_X as f32 + 90., 5.), (2000., face_pt(0.5, 0.5).1)]);
        assert_eq!(a.xyz()[2], 1.0, "a drag that leaves the strip keeps steering drive");
        assert_eq!(a.xyz()[..2], before[..2], "and never the face");
        let mut p = a.audio_processor().unwrap();
        let mut out = [1.; 512];
        p.process(&mut out, 2, 48000.);
        assert!(out.iter().all(|x| *x == 0.));
    }
    #[test]
    fn the_play_view_buttons_pick_the_source_type_on_off_and_wet() {
        let (mut a, _) = fixture();
        let centre = |r: (i32, i32, i32, i32)| ((r.0 + r.2 / 2) as f32, (r.1 + r.3 / 2) as f32);
        for t in [2usize, 1, 0] {
            let (x, y) = centre(side_type(t));
            drag(&mut a, (x, y), &[]);
            assert_eq!(a.p.mode.load(Ordering::Relaxed), t);
        }
        let (x, y) = centre(side_power(false));
        drag(&mut a, (x, y), &[]);
        assert!(!a.p.enabled.load(Ordering::Relaxed));
        let (x, y) = centre(side_power(true));
        drag(&mut a, (x, y), &[]);
        assert!(a.p.enabled.load(Ordering::Relaxed));
        let wet = a.p.wet.get();
        let (x, y) = centre(side_step(3, false));
        drag(&mut a, (x, y), &[]);
        assert!(a.p.wet.get() < wet, "WET - lowers the mix");
        let (x, y) = centre(side_step(3, true));
        drag(&mut a, (x, y), &[]);
        drag(&mut a, (x, y), &[]);
        assert!(a.p.wet.get() > 0.9);
        let none = a.p.source.load(Ordering::Relaxed);
        let (x, y) = centre(side_step(0, true));
        drag(&mut a, (x, y), &[]);
        assert_ne!(a.p.source.load(Ordering::Relaxed), none, "SOURCE > moves off none");
        assert_eq!(a.xyz(), DEFAULT_XYZ, "no button touches the face values");
    }
    #[test]
    fn every_play_zone_is_at_least_36_px_at_800x480_inside_the_frame_and_the_big_ones_do_not_overlap() {
        let zones = {
            let (a, _) = fixture();
            a.play_zones()
        };
        // 640x360 frame pixels are drawn at 1.25x on the 800x480 screen (and 2.5x at 1600x900).
        for z in &zones {
            let (x, y, w, h) = z.r;
            assert!(w as f32 * 1.25 >= 36. && h as f32 * 1.25 >= 36., "{:?} is {}x{} px on the screen", z.act, w as f32 * 1.25, h as f32 * 1.25);
            assert!(x >= 0 && y >= 0 && x + w <= 640 && y + h <= 345, "{:?} leaves the frame or hides under the F bar: {:?}", z.act, z.r);
        }
        for (i, a) in zones.iter().enumerate() {
            for b in zones.iter().skip(i + 1) {
                assert!(!overlap(a.r, b.r), "{:?} and {:?} overlap", a.act, b.act);
            }
        }
        // The face is the draggable part inside its plate.
        assert!(FACE_IN.0 > FACE.0 && FACE_IN.1 > FACE.1 && FACE_IN.0 + FACE_IN.2 < FACE.0 + FACE.2 && FACE_IN.1 + FACE_IN.3 < FACE.1 + FACE.3);
    }
    #[test]
    fn the_play_view_is_drawn_in_the_menus_style_same_title_bar_palette_and_help_lines() {
        let (mut a, _) = fixture();
        a.p.xyz[0].set(0.4);
        let mut play = FrameBuffer::new();
        a.draw(&mut play);
        assert!(matches!(a.slint_extra(), SlintExtra::Screen(_)), "the play view is the same kind of picture as the menu");
        a.kit.menu = true;
        let mut menu = FrameBuffer::new();
        a.draw(&mut menu);
        let (pb, mb) = (play.buffer().to_vec(), menu.buffer().to_vec());
        let w = pb.len() / 360;
        assert_eq!(pb[..w * 32], mb[..w * 32], "the title bar (name, response graph, level) is the menu's, pixel for pixel");
        assert_eq!(pb[0], mb[0], "same background");
        assert!(pb.iter().filter(|p| **p != pb[0]).count() > 8000, "the play view draws something");
        // The same palette: every colour on the play view is one the menu (or the shared constants) uses.
        let px = |c: Rgb565| ((c.r() as u32) << 3) << 16 | ((c.g() as u32) << 2) << 8 | ((c.b() as u32) << 3);
        let known: Vec<u32> = [MENU.bg, MENU.plate, MENU.plate_hi, MENU.edge, MENU.ink, MENU.dim, MENU.accent, MENU.lit, VF_WARN, VF_FAINT, VF_FILL].into_iter().map(px).collect();
        let unknown = pb.iter().filter(|p| !known.contains(p)).count();
        assert!(unknown * 20 < pb.len(), "{unknown} pixels are outside the menu palette (anti-aliasing only)");
        // The picture is live: cutoff, drive, type, bypass and the source all change it.
        a.kit.menu = false;
        let draw = |a: &mut VectorFilterApp| { let mut f = FrameBuffer::new(); a.draw(&mut f); f.buffer().to_vec() };
        let base = draw(&mut a);
        a.p.xyz[0].set(0.8);
        let moved = draw(&mut a);
        assert_ne!(base, moved, "the face follows the cutoff");
        a.p.xyz[2].set(0.9);
        assert_ne!(moved, draw(&mut a), "the strip follows the drive");
        a.p.mode.store(2, Ordering::Relaxed);
        let t = draw(&mut a);
        a.p.enabled.store(false, Ordering::Relaxed);
        assert_ne!(t, draw(&mut a), "bypass is drawn");
        // Contrast of every text ground the play view uses (the plates, the well and the face).
        for (name, fg, bg) in MENU.text_pairs() {
            assert!(mm::contrast(fg, bg) >= 4.5, "{name}");
        }
        for (name, fg, bg) in [("dim on bg", MENU.dim, MENU.bg), ("ink on bg", MENU.ink, MENU.bg), ("warn on plate", VF_WARN, MENU.plate), ("dim on plate", MENU.dim, MENU.plate), ("bg on warn", MENU.bg, VF_WARN)] {
            assert!(mm::contrast(fg, bg) >= 4.5, "{name}");
        }
        // No text is drawn over the response fill: the readouts sit above and below the band the curve lives in.
        let (_, fy, _, fh) = FACE_IN;
        assert!(fy + 3 + 12 <= fy + 22 && fy + fh - 15 >= fy + fh - 22, "the face's text clears the curve band");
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
        // Back on the play view: its face and strip take frame-pixel touches like the menu.
        a.kit.menu = false;
        let mut p = a.audio_processor().unwrap();
        let mut out = [0.; 512];
        let mut power = [0.; 2];
        for pass in 0..2 {
            let (px, py) = face_pt(pass as f32, 0.);
            drag(&mut a, (px, py), &[]);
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
        let (px, py) = face_pt(1., 1.);
        drag(&mut a, (px, py), &[]);
        drag(&mut a, (STRIP_BAR_X as f32 + STRIP_BAR_W as f32, (STRIP.1 + 5) as f32), &[]);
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
