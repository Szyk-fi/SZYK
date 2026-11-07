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
            _ => self.p.mode.store(
                (self.p.mode.load(Ordering::Relaxed) as i32 + d).rem_euclid(3) as usize,
                Ordering::Relaxed,
            ),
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
// ---- the menu: source bar, response graph with a live scope, type chips and four parameter cells (frame pixels, 640 x 360) ----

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
/// The "no source" warning colour (amber) and the bypass red, both read on `bg` and on the plates.
const VF_WARN: Rgb565 = Rgb565::new(31, 46, 8);

/// What a tap on a zone does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Select,
    Step(i32),
    /// Sets the row's 0..1 value from where along the zone the finger landed.
    Set,
    Bypass,
    Type(usize),
}

#[derive(Clone, Copy, Debug)]
struct Zone {
    r: (i32, i32, i32, i32),
    row: usize,
    act: Do,
}

const BYPASS_PILL: (i32, i32, i32, i32) = (486, 4, 142, 32);
const SRC_BAR: (i32, i32, i32, i32) = (12, 42, 616, 34);
const SRC_BTN: [(i32, i32, i32, i32); 2] = [(506, 44, 56, 30), (566, 44, 58, 30)];
const GRAPH: (i32, i32, i32, i32) = (12, 84, 372, 160);
/// Parameter row (menu row) shown in cell `i`.
const CELL_ROWS: [usize; 4] = [1, 2, 3, 4];
const CELL_GROUP: [&str; 4] = ["SHAPE", "SHAPE", "GRIT", "BLEND"];

fn type_chip(i: usize) -> (i32, i32, i32, i32) {
    (392, 84 + i as i32 * 54, 236, 52)
}
fn cell(i: usize) -> (i32, i32, i32, i32) {
    (12 + i as i32 * 155, 252, 151, 70)
}
/// The slider track of cell `i` (the tap target that sets the value).
fn track(i: usize) -> (i32, i32, i32, i32) {
    let c = cell(i);
    (c.0 + 4, c.1 + 38, c.2 - 8, 30)
}

fn help_for(row: usize) -> &'static str {
    match row {
        0 => "SOURCE: the app whose sound gets filtered. With no source there is nothing to hear.",
        1 => "CUTOFF: where the filter starts to cut. Low is dark and muffled, high is open and bright.",
        2 => "RESONANCE: boosts the sound right at the cutoff. High values whistle and ring.",
        3 => "DRIVE: pushes the signal harder into the filter for warmth and grit.",
        4 => "WET: how much filtered sound you hear. 0% is the plain source, 100% is all filter.",
        _ => "TYPE: low pass keeps the lows, band pass a slice around the cutoff, high pass the highs.",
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
        let mut z = vec![
            Zone { r: SRC_BAR, row: 0, act: Do::Select },
            Zone { r: SRC_BTN[0], row: 0, act: Do::Step(-1) },
            Zone { r: SRC_BTN[1], row: 0, act: Do::Step(1) },
            Zone { r: BYPASS_PILL, row: 0, act: Do::Bypass },
        ];
        for t in 0..MODES.len() {
            z.push(Zone { r: type_chip(t), row: 5, act: Do::Type(t) });
        }
        for (i, row) in CELL_ROWS.iter().enumerate() {
            z.push(Zone { r: cell(i), row: *row, act: Do::Select });
            z.push(Zone { r: track(i), row: *row, act: Do::Set });
        }
        z
    }

    /// A tap on the menu, in frame pixels: selects the row under it and does what the zone says.
    fn menu_tap(&mut self, x: f32, y: f32) {
        let hit = self.menu_zones().into_iter().rev().find(|z| {
            let (zx, zy, zw, zh) = z.r;
            x >= zx as f32 && y >= zy as f32 && x < (zx + zw) as f32 && y < (zy + zh) as f32
        });
        let Some(z) = hit else { return };
        if z.act != Do::Bypass {
            self.list.selected = z.row;
        }
        match z.act {
            Do::Select => {}
            Do::Step(d) => self.edit_row(z.row, d),
            Do::Bypass => {
                self.p.enabled.fetch_xor(true, Ordering::Relaxed);
            }
            Do::Type(t) => self.p.mode.store(t.min(MODES.len() - 1), Ordering::Relaxed),
            Do::Set => {
                let (tx, _, tw, _) = z.r;
                let f = ((x - tx as f32) / tw as f32).clamp(0., 1.);
                match z.row {
                    1..=3 => self.p.xyz[z.row - 1].set(f),
                    4 => self.p.wet.set(f),
                    _ => {}
                }
            }
        }
    }

    fn draw_menu(&mut self, f: &mut FrameBuffer) {
        let p = &MENU;
        let sel = self.list.selected.min(5);
        let enabled = self.p.enabled.load(Ordering::Relaxed);
        let src = self.p.source.load(Ordering::Relaxed);
        let mode = self.p.mode.load(Ordering::Relaxed).min(MODES.len() - 1);
        let xyz = self.xyz();
        let wave = self.p.wave.lock().map(|w| w.clone()).unwrap_or_default();
        let peak = wave.iter().fold(0.0f32, |m, v| m.max(v.abs())).clamp(0.0, 1.0);

        f.clear(p.bg).ok();
        kk::text(f, "VECTOR FILTER", 12, 4, Size2::Large, p.ink, -1);
        // Bypass pill: lit when the filter is on.
        let (bx, by, bw, bh) = BYPASS_PILL;
        mm::cell(f, bx, by, bw, bh, 10, if enabled { p.lit } else { p.plate_hi }, if enabled { p.lit } else { VF_WARN });
        kk::text(f, if enabled { "FILTER ON" } else { "BYPASSED" }, bx + bw / 2, by + 8, Size2::Medium, if enabled { p.bg } else { VF_WARN }, 0);

        // Source bar.
        let (sx, sy, sw, sh) = SRC_BAR;
        mm::cell(f, sx, sy, sw, sh, 6, p.plate, if sel == 0 { p.accent } else { p.edge });
        kk::text(f, "SOURCE", sx + 10, sy + 9, Size2::Medium, p.dim, -1);
        let name = self.bus.source_name(src);
        if src == NO_SOURCE {
            kk::text(f, "NONE: TAP > TO CHOOSE", sx + 100, sy + 9, Size2::Medium, VF_WARN, -1);
        } else {
            kk::text(f, &mm::fit(&name, 270, Size2::Medium), sx + 100, sy + 9, Size2::Medium, p.ink, -1);
        }
        for (i, &(x, y, w, h)) in SRC_BTN.iter().enumerate() {
            mm::cell(f, x, y, w, h, 5, p.plate_hi, p.edge);
            kk::text(f, if i == 0 { "<" } else { ">" }, x + w / 2, y + 7, Size2::Medium, p.ink, 0);
        }
        // Live input / output level next to the source name.
        mm::cell(f, 392, sy + 12, 100, 10, 4, p.bg, p.edge);
        kk::rect(f, 394, sy + 14, ((96.0 * peak) as i32).max(if src == NO_SOURCE { 0 } else { 2 }), 6, p.lit);

        // The response graph, with the output scope along its foot.
        let (gx, gy, gw, gh) = GRAPH;
        mm::cell(f, gx, gy, gw, gh, 6, p.plate, p.edge);
        let (cx0, cx1) = (gx + 6, gx + gw - 6);
        let (top, base) = (gy + 10, gy + gh - 40);
        for g in 1..4 {
            kk::rect(f, cx0, top + (base - top) * g / 4, cx1 - cx0, 1, Rgb565::new(3, 10, 12));
        }
        let curve = response(xyz[0], xyz[1], xyz[2], mode);
        let col_w = ((cx1 - cx0) as f32 / (curve.len() - 1) as f32).ceil() as i32 + 1;
        let mut prev: Option<(i32, i32)> = None;
        for pt in &curve {
            let x = cx0 + (pt[0] * (cx1 - cx0) as f32) as i32;
            let y = base - (pt[1] * (base - top) as f32) as i32;
            kk::rect(f, x, y, col_w, base - y, if enabled { Rgb565::new(2, 18, 16) } else { Rgb565::new(3, 10, 12) });
            if let Some((px, py)) = prev {
                kk::line(f, px, py, x, y, 2, if enabled { p.lit } else { p.dim });
            }
            prev = Some((x, y));
        }
        let mx = cx0 + (xyz[0] * (cx1 - cx0) as f32) as i32;
        kk::rect(f, mx, top - 4, 2, base - top + 4, if sel == 1 { p.accent } else { p.ink });
        kk::text(f, "CUTOFF", (mx + 6).min(cx1 - 48), top - 2, Size2::Small, p.ink, -1);
        kk::text(f, "LOW", cx0 + 2, base + 3, Size2::Small, p.dim, -1);
        kk::text(f, "HIGH", cx1 - 2, base + 3, Size2::Small, p.dim, 1);
        // Scope: the real output.
        let (oy, oh) = (gy + gh - 28, 22);
        if src != NO_SOURCE {
            kk::rect(f, cx0, oy + oh / 2, cx1 - cx0, 1, Rgb565::new(3, 12, 12));
        }
        let n = wave.len().max(1);
        let mut last: Option<(i32, i32)> = None;
        for (i, v) in wave.iter().enumerate() {
            let x = cx0 + (i * (cx1 - cx0) as usize / n) as i32;
            let y = oy + oh / 2 - (v.clamp(-1.0, 1.0) * (oh / 2) as f32) as i32;
            if let Some((lx, ly)) = last {
                kk::line(f, lx, ly, x, y, 1, p.ink);
            }
            last = Some((x, y));
        }
        if src == NO_SOURCE {
            kk::text(f, "NO SOURCE", cx0 + (cx1 - cx0) / 2, oy + 5, Size2::Small, VF_WARN, 0);
        }

        // Type chips: what each one keeps, drawn as a little response.
        let kinds = ["LOW PASS", "BAND PASS", "HIGH PASS"];
        let keeps = ["keeps the lows", "keeps a slice", "keeps the highs"];
        for t in 0..MODES.len() {
            let (x, y, w, h) = type_chip(t);
            let live = t == mode;
            mm::cell(f, x, y, w, h, 6, if live { p.lit } else { p.plate }, if live { p.lit } else if sel == 5 { p.accent } else { p.edge });
            let ink = if live { p.bg } else { p.ink };
            kk::text(f, kinds[t], x + 64, y + 9, Size2::Medium, ink, -1);
            kk::text(f, keeps[t], x + 64, y + 30, Size2::Small, if live { p.bg } else { p.dim }, -1);
            let glyph: Vec<[f32; 2]> = response(0.5, 0.0, 0.0, t).into_iter().step_by(10).collect();
            let mut last: Option<(i32, i32)> = None;
            for g in &glyph {
                let gx2 = x + 10 + (g[0] * 44.0) as i32;
                let gy2 = y + h - 10 - (g[1] * 30.0) as i32;
                if let Some((lx, ly)) = last {
                    kk::line(f, lx, ly, gx2, gy2, 2, ink);
                }
                last = Some((gx2, gy2));
            }
        }

        // The four parameter cells.
        for (i, &row) in CELL_ROWS.iter().enumerate() {
            let (x, y, w, h) = cell(i);
            let on = sel == row;
            mm::cell(f, x, y, w, h, 6, if on { p.plate_hi } else { p.plate }, if on { p.accent } else { p.edge });
            let (name, value) = (self.rows()[row].0.clone(), self.rows()[row].1.clone());
            let _ = name;
            kk::text(f, ["CUTOFF", "RESONANCE", "DRIVE", "WET"][i], x + 8, y + 5, Size2::Medium, if on { p.accent } else { p.ink }, -1);
            kk::text(f, CELL_GROUP[i], x + w - 8, y + 8, Size2::Small, p.dim, 1);
            kk::text(f, &value, x + 8, y + 21, Size2::Medium, p.ink, -1);
            let (tx, ty, tw, _) = track(i);
            let v = match row {
                1..=3 => self.p.xyz[row - 1].get(),
                _ => self.p.wet.get(),
            }
            .clamp(0., 1.);
            kk::round_rect(f, tx, ty + 9, tw, 14, 6, p.bg);
            kk::round_rect(f, tx, ty + 9, ((tw as f32 * v) as i32).max(12), 14, 6, if on { p.accent } else { p.lit });
        }
        if sel == 0 {
            let (x, y, w, h) = SRC_BAR;
            mm::focus(f, x, y, w, h, 6, p.accent);
        }

        kk::text(f, &mm::fit(help_for(sel), 616, Size2::Small), 12, 328, Size2::Small, p.ink, -1);
        kk::text(f, "UP/DOWN: ROW   LEFT/RIGHT: VALUE   PRESS KNOB: RESET   TAP A BAR TO SET IT   R1: PLAY VIEW", 12, 344, Size2::Small, p.dim, -1);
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
        self.list.navigate_input(i, 6, self.nav.get() as i32);
        self.edit_row(self.list.selected, i.knob2);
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
        ]
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        if self.kit.menu {
            if x < 0. || y < 0. {
                self.menu_down = false;
            } else if !self.menu_down {
                self.menu_down = true;
                self.menu_tap(x, y);
            }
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
        let mut fb = FrameBuffer::new();
        self.draw_menu(&mut fb);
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
    #[test]
    fn the_menu_keeps_its_six_rows_and_every_touch_zone_is_at_least_29_frame_pixels() {
        let (a, _) = in_menu();
        let rows: Vec<String> = a.slint_rows().into_iter().map(|r| r.0).collect();
        assert_eq!(rows, ["Source", "X \u{B7} Cutoff", "Y \u{B7} Resonance", "Z \u{B7} Drive", "Wet", "Filter type"]);
        let zones = a.menu_zones();
        for row in 0..6 {
            assert!(zones.iter().any(|z| z.row == row), "row {row} has a touch zone");
        }
        for z in &zones {
            assert!(z.r.2 >= 29 && z.r.3 >= 29, "{z:?} is too small to touch");
            assert!(z.r.0 >= 0 && z.r.1 >= 0 && z.r.0 + z.r.2 <= 640 && z.r.1 + z.r.3 <= 360, "{z:?} is on the panel");
        }
    }
    #[test]
    fn taps_set_the_bars_pick_the_type_toggle_the_bypass_and_step_the_source() {
        let (mut a, input) = in_menu();
        tap(&mut a, track(0), 0.25);
        assert!((a.p.xyz[0].get() - 0.25).abs() < 0.03, "cutoff {}", a.p.xyz[0].get());
        assert_eq!(a.list.selected, 1);
        tap(&mut a, track(3), 1.0);
        assert!(a.p.wet.get() > 0.95);
        tap(&mut a, track(3), 0.0);
        assert!(a.p.wet.get() < 0.05);
        tap(&mut a, type_chip(2), 0.5);
        assert_eq!(a.p.mode.load(Ordering::Relaxed), 2);
        assert_eq!(a.list.selected, 5);
        tap(&mut a, BYPASS_PILL, 0.5);
        assert!(!a.p.enabled.load(Ordering::Relaxed));
        tap(&mut a, BYPASS_PILL, 0.5);
        assert!(a.p.enabled.load(Ordering::Relaxed));
        drop(input);
        assert_eq!(a.p.source.load(Ordering::Relaxed), NO_SOURCE);
        tap(&mut a, SRC_BTN[1], 0.5);
        assert_ne!(a.p.source.load(Ordering::Relaxed), NO_SOURCE, "[>] picks a source");
        // A finger that stays down acts once.
        let before = a.p.xyz[1].get();
        a.slint_pointer_pick(track(1).0 as f32 + 10., track(1).1 as f32 + 5.);
        a.slint_pointer_pick(track(1).0 as f32 + 100., track(1).1 as f32 + 5.);
        a.slint_pointer_pick(-1., -1.);
        assert_ne!(a.p.xyz[1].get(), before);
    }
    #[test]
    fn the_menu_reads_at_4_5_to_1_draws_cells_and_shows_the_live_state() {
        for (name, fg, bg) in MENU.text_pairs() {
            let c = mm::contrast(fg, bg);
            assert!(c >= 4.5, "{name}: {c:.2}");
        }
        for (name, fg, bg) in [("warn on bg", VF_WARN, MENU.bg), ("warn on plate_hi", VF_WARN, MENU.plate_hi), ("bg on accent", MENU.bg, MENU.accent)] {
            assert!(mm::contrast(fg, bg) >= 4.5, "{name}");
        }
        let (mut a, _) = in_menu();
        let mut fb = FrameBuffer::new();
        a.draw(&mut fb);
        let first = fb.buffer().to_vec();
        assert!(first.iter().filter(|p| **p != first[0]).count() > 8000);
        // The picture follows the cutoff: moving it changes the pixels.
        a.p.xyz[0].set(0.2);
        let mut fb2 = FrameBuffer::new();
        a.draw(&mut fb2);
        assert_ne!(first, fb2.buffer().to_vec(), "the graph moves with the cutoff");
        assert!(matches!(a.slint_extra(), SlintExtra::Screen(_)));
        for row in 0..6 {
            assert!(!help_for(row).is_empty() && help_for(row).chars().count() <= 102, "row {row} help fits one line");
        }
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
