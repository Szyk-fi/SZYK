//! PLAITS on the wide canvas, the "Chart" slide: one long picture of thirteen screens of 800 px (HOME, ENGINES, TONE,
//! ENV, VOICE, RATE, DEPTH, TARGET, ARP, ASSIGN, RANGE, KEYS, SCOPE) in two themes, cream chart paper and navy. The look
//! is the mock `claude/rove-plaits-chart-mockup-29nov.html`: grid paper behind every picture, tick-scale sliders (rail,
//! ticks, a marker and a fill), tab-like segments for the choices, flat colours, nothing smaller than 14 px.
//!
//! The app owns the whole 800 x 432 window (`App::wide_modal`) and draws its own bottom bar, position only (thirteen
//! segments and a bracket). It also keeps the platter (`App::platter`): the platter turns the lit value (L1 fine), the
//! view is moved with the bar, R1, K1 and a finger on the background. Every parameter, range and default is the one
//! the menu always had (`Params`, `Selection`, `edit`, `reset`): only the picture is new, and the sound is untouched.
//!
//! `plaits_wide_draw.rs` has the palettes, the shapes and the screens; this file the state, the geometry (one list of
//! hit zones the touch and the tests read), the touch and the platter.

use super::*;
use crate::apps::podcast::ride::{Ride, Target as RideTarget, FINE, TORQUE_LIMIT};
use crate::platter::{Haptic, Motor, Reading};
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::wide_kit::Rect;

pub const W: i32 = 800;
pub const H: i32 = 432;
pub const N: usize = 13;
pub const MAX_SCROLL: f32 = ((N - 1) as i32 * W) as f32;

pub const S_HOME: usize = 0;
pub const S_ENGINES: usize = 1;
pub const S_TONE: usize = 2;
pub const S_ENV: usize = 3;
pub const S_VOICE: usize = 4;
pub const S_RATE: usize = 5;
pub const S_DEPTH: usize = 6;
pub const S_TARGET: usize = 7;
pub const S_ARP: usize = 8;
pub const S_ASSIGN: usize = 9;
pub const S_RANGE: usize = 10;
pub const S_KEYS: usize = 11;
pub const S_SCOPE: usize = 12;

pub const SECTIONS: [&str; N] = ["HOME", "ENGINES", "TONE", "ENV", "VOICE", "RATE", "DEPTH", "TARGET", "ARP", "ASSIGN", "RANGE", "KEYS", "SCOPE"];
static PANELS: [Panel; N] = {
    let mut p = [Panel { name: "", width: W }; N];
    let mut i = 0;
    while i < N {
        p[i].name = SECTIONS[i];
        i += 1;
    }
    p
};
/// The thirteen screens as the shell sees them: 800 px each, no gap, no margin.
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

// ------------------------------------------------------------------------------------------------ geometry

/// the content of a screen ends here; the bar is below
pub const BAR_Y: i32 = 396;
pub const SEG_X: i32 = 10;
pub const SEG_W: i32 = 60;
pub const SEG_Y: i32 = 402;
pub const SEG_H: i32 = 22;

pub const THEME_RECT: Rect = Rect::new(720, 6, 46, 38);
pub const NOTE_RECT: Rect = Rect::new(640, 12, 64, 30);
/// the picture under the words of a slider screen
pub const PIC: Rect = Rect::new(24, 148, 208, 144);
pub const SL_TOP: f32 = 112.0;
pub const SL_BOT: f32 = 280.0;
pub const PRESETS: [(&str, u32, [f32; 5]); 6] = [
    ("GLASS CHOIR", 12, [0.35, 0.6, 0.5, 0.7, 0.4]),
    ("WET BASS", 8, [0.3, 0.25, 0.7, 0.3, 0.3]),
    ("BELL CLOUD", 20, [0.7, 0.8, 0.5, 0.9, 0.6]),
    ("KICK 909", 21, [0.5, 0.4, 0.3, 0.35, 0.2]),
    ("VOWEL PAD", 15, [0.2, 0.4, 0.6, 0.8, 0.5]),
    ("RAVE STAB", 14, [0.6, 0.7, 0.4, 0.25, 0.8]),
];
/// the pad rank the touch plays (HOME's picture, the NOTE key)
pub const TOUCH_RANK: i32 = 4;

pub fn preset_rect(i: usize) -> Rect {
    Rect::new(24 + i as i32 * 102, 46, 96, 24)
}
pub const XY_RECT: Rect = Rect::new(24, 86, 516, 206);
pub fn home_eng_rect(k: usize) -> Rect {
    Rect::new(560, 104 + k as i32 * 30, 216, 28)
}
pub fn macro_rect(i: usize) -> Rect {
    Rect::new(24 + i as i32 * 154, 308, 140, 86)
}
pub const MACROS: [Selection; 5] = [Selection::Harmonics, Selection::Timbre, Selection::Morph, Selection::Decay, Selection::Colour];
pub fn bank_cell(q: usize) -> Rect {
    Rect::new(24 + (q / 8) as i32 * 256, 108 + (q % 8) as i32 * 28, 248, 26)
}
/// the two firmware tabs of ENGINES and the options of a segment: option `i` of `n` in a box
pub fn seg_opt(r: Rect, n: usize, i: usize) -> Rect {
    let cw = r.w as f32 / n as f32;
    let x0 = (r.x as f32 + cw * i as f32).round() as i32;
    let x1 = (r.x as f32 + cw * (i + 1) as f32).round() as i32;
    Rect::new(x0, r.y, x1 - x0, r.h)
}
pub const FW_RECT: Rect = Rect::new(600, 50, 176, 28);
/// the six choice pairs of VOICE: (control, column, row)
pub const VOICE_SEGS: [(Selection, i32, i32); 6] = [
    (Selection::VoiceMode, 0, 0),
    (Selection::EnvMode, 1, 0),
    (Selection::ChordMode, 0, 1),
    (Selection::ChordSize, 1, 1),
    (Selection::OutputMode, 0, 2),
    (Selection::Firmware, 1, 2),
];
pub fn voice_seg_rect(c: i32, r: i32) -> Rect {
    Rect::new(250 + c * 270, 92 + r * 66 + 18, 258, 40)
}
pub fn chord_chip(i: usize) -> Rect {
    Rect::new(24 + (i % 2) as i32 * 104, 224 + (i / 2) as i32 * 27, 100, 25)
}
pub fn target_cell(i: usize) -> Rect {
    Rect::new(24 + (i % 3) as i32 * 256, 94 + (i / 3) as i32 * 76, 248, 68)
}
pub const ARP_ON_RECT: Rect = Rect::new(264, 106, 220, 48);
pub fn arp_pat_rect(i: usize) -> Rect {
    Rect::new(264 + (i % 2) as i32 * 112, 188 + (i / 2) as i32 * 54, 106, 48)
}
pub const ARP_RATE_X: f32 = 640.0;
pub const ASSIGN_SELS: [Selection; 6] = [Selection::StickX, Selection::StickY, Selection::HandL, Selection::HandR, Selection::ModWheel, Selection::Aftertouch];
pub fn assign_cell(i: usize) -> Rect {
    Rect::new(250 + (i % 2) as i32 * 270, 94 + (i / 2) as i32 * 74, 258, 66)
}
pub const THEREMIN_RECT: Rect = Rect::new(460, 106, 200, 34);
pub const VELCOL_RECT: Rect = Rect::new(460, 174, 200, 34);
pub fn audio_chip(i: usize) -> Rect {
    Rect::new(460 + (i % 4) as i32 * 78, 244 + (i / 4) as i32 * 30, 74, 26)
}
pub fn root_cell(i: usize) -> Rect {
    Rect::new(24 + (i % 6) as i32 * 42, 108 + (i / 6) as i32 * 40, 38, 36)
}
pub fn scale_cell(i: usize) -> Rect {
    Rect::new(300 + (i % 2) as i32 * 240, 108 + (i / 2) as i32 * 26, 234, 23)
}
pub const ROLL_SEG: Rect = Rect::new(24, 220, 252, 34);
pub const ROLL_SLIDER: Rect = Rect::new(24, 278, 252, 34);
pub const ROLL_STRIP_BOTTOM: i32 = 388;
pub fn scope_tab(i: usize) -> Rect {
    Rect::new(400 + i as i32 * 96, 50, 94, 28)
}

/// The x of the centre of slider `i` of `n` on a slider screen.
pub fn col_x(i: usize, n: usize) -> f32 {
    250.0 + col_sp(n) * (i as f32 + 0.5)
}
pub fn col_sp(n: usize) -> f32 {
    (520.0 / n as f32).min(76.0)
}

/// What a touch can land on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    /// a slider: its control, the length of the drag that spans its range, and whether the drag is sideways
    Slide(Selection, f32, bool),
    /// a choice by its place in the list
    Set(Selection, usize),
    /// a cell that steps: its left half one back, its right half one on
    Step(Selection),
    Engine(usize),
    Preset(usize),
    /// HOME's picture: Harmonics across, Timbre up, and the note plays
    Xy,
}

impl Hit {
    pub fn sel(&self) -> Option<Selection> {
        match *self {
            Hit::Slide(s, _, _) | Hit::Set(s, _) | Hit::Step(s) => Some(s),
            Hit::Engine(_) => Some(Selection::Engine),
            Hit::Preset(_) | Hit::Xy => None,
        }
    }
}

/// The controls of a screen in the order the D-pad walks them.
pub fn lit_list(sc: usize) -> Vec<Selection> {
    let slots = |f: fn(usize) -> Selection| (0..NUM_MOD_SLOTS).map(f).collect::<Vec<_>>();
    match sc {
        S_HOME => vec![Selection::Engine, Selection::Harmonics, Selection::Timbre, Selection::Morph, Selection::Decay, Selection::Colour],
        S_ENGINES => vec![Selection::Engine, Selection::Firmware],
        S_TONE => vec![Selection::Harmonics, Selection::Timbre, Selection::Morph, Selection::Colour],
        S_ENV => vec![Selection::Attack, Selection::Decay, Selection::Sustain, Selection::Release, Selection::Octave],
        S_VOICE => vec![Selection::VoiceMode, Selection::EnvMode, Selection::ChordMode, Selection::ChordSize, Selection::OutputMode, Selection::Firmware, Selection::ChordType],
        S_RATE => slots(Selection::ModRate),
        S_DEPTH => slots(Selection::ModDepth),
        S_TARGET => slots(Selection::ModTarget),
        S_ARP => vec![Selection::ArpOn, Selection::ArpPattern, Selection::ArpRate],
        S_ASSIGN => ASSIGN_SELS.to_vec(),
        S_RANGE => vec![Selection::HandRange, Selection::BendRange, Selection::Theremin, Selection::VelColour, Selection::AudioIn],
        S_KEYS => vec![Selection::RootNote, Selection::ScaleType, Selection::RollVisible, Selection::RollHeight],
        S_SCOPE => vec![Selection::AnalyzerType],
        _ => Vec::new(),
    }
}

fn slider_zone(cx: f32, sp: f32) -> Rect {
    Rect::new((cx - sp / 2.0).round() as i32, 80, sp as i32, 252)
}

/// Every place on screen `sc` that answers a touch, in the screen's own coordinates, first match wins.
pub fn zones(sc: usize, engines: usize, cur: usize) -> Vec<(Rect, Hit)> {
    let mut v: Vec<(Rect, Hit)> = Vec::new();
    let span = SL_BOT - SL_TOP;
    let sliders = |v: &mut Vec<(Rect, Hit)>, sels: &[Selection]| {
        let n = sels.len();
        for (i, s) in sels.iter().enumerate() {
            v.push((slider_zone(col_x(i, n), col_sp(n)), Hit::Slide(*s, span, false)));
        }
    };
    match sc {
        S_HOME => {
            for i in 0..PRESETS.len() {
                v.push((preset_rect(i), Hit::Preset(i)));
            }
            for (i, s) in MACROS.iter().enumerate() {
                v.push((macro_rect(i), Hit::Slide(*s, 140.0, true)));
            }
            for k in 0..6usize {
                let len = engines.max(1);
                v.push((home_eng_rect(k), Hit::Engine((cur + k + len - 3) % len)));
            }
            v.push((XY_RECT, Hit::Xy));
        }
        S_ENGINES => {
            for i in 0..2 {
                v.push((seg_opt(FW_RECT, 2, i), Hit::Set(Selection::Firmware, i)));
            }
            for q in 0..engines {
                v.push((bank_cell(q), Hit::Engine(q)));
            }
        }
        S_TONE => sliders(&mut v, &lit_list(sc)),
        S_ENV => sliders(&mut v, &lit_list(sc)),
        S_VOICE => {
            for (sel, c, r) in VOICE_SEGS {
                for i in 0..2 {
                    v.push((seg_opt(voice_seg_rect(c, r), 2, i), Hit::Set(sel, i)));
                }
            }
            for i in 0..CHORD_TYPES.len() {
                v.push((chord_chip(i), Hit::Set(Selection::ChordType, i)));
            }
        }
        S_RATE | S_DEPTH => sliders(&mut v, &lit_list(sc)),
        S_TARGET => {
            for i in 0..NUM_MOD_SLOTS {
                v.push((target_cell(i), Hit::Step(Selection::ModTarget(i))));
            }
        }
        S_ARP => {
            for i in 0..2 {
                v.push((seg_opt(ARP_ON_RECT, 2, i), Hit::Set(Selection::ArpOn, i)));
            }
            for i in 0..ARP_PATTERN_NAMES.len() {
                v.push((arp_pat_rect(i), Hit::Set(Selection::ArpPattern, i)));
            }
            v.push((slider_zone(ARP_RATE_X, 76.0), Hit::Slide(Selection::ArpRate, span, false)));
        }
        S_ASSIGN => {
            for (i, s) in ASSIGN_SELS.iter().enumerate() {
                v.push((assign_cell(i), Hit::Step(*s)));
            }
        }
        S_RANGE => {
            sliders(&mut v, &[Selection::HandRange, Selection::BendRange]);
            for i in 0..2 {
                v.push((seg_opt(THEREMIN_RECT, 2, i), Hit::Set(Selection::Theremin, i)));
                v.push((seg_opt(VELCOL_RECT, 2, i), Hit::Set(Selection::VelColour, i)));
            }
            for i in 0..play::TARGETS.len() {
                v.push((audio_chip(i), Hit::Set(Selection::AudioIn, i)));
            }
        }
        S_KEYS => {
            for i in 0..12 {
                v.push((root_cell(i), Hit::Set(Selection::RootNote, i)));
            }
            for i in 0..SCALE_TYPES.len() {
                v.push((scale_cell(i), Hit::Set(Selection::ScaleType, i)));
            }
            for i in 0..2 {
                v.push((seg_opt(ROLL_SEG, 2, i), Hit::Set(Selection::RollVisible, i)));
            }
            v.push((ROLL_SLIDER, Hit::Slide(Selection::RollHeight, 252.0, true)));
        }
        S_SCOPE => {
            for i in 0..4 {
                v.push((scope_tab(i), Hit::Set(Selection::AnalyzerType, i)));
            }
        }
        _ => {}
    }
    v
}

// ------------------------------------------------------------------------------------------------ the controls

/// How a control is turned.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// a smooth value
    Float,
    /// a whole number from lo to hi (a slider that steps)
    Stepped(i32, i32),
    /// a choice
    Pick,
}

impl PlaitsApp {
    pub(super) fn w_kind(&self, sel: Selection) -> Kind {
        match sel {
            Selection::Harmonics
            | Selection::Timbre
            | Selection::Morph
            | Selection::Decay
            | Selection::Attack
            | Selection::Sustain
            | Selection::Release
            | Selection::Colour
            | Selection::ModRate(_)
            | Selection::ModDepth(_)
            | Selection::ArpRate => Kind::Float,
            Selection::Octave => Kind::Stepped(-4, 4),
            Selection::RollHeight => Kind::Stepped(MIN_ROLL_HEIGHT, MAX_ROLL_HEIGHT),
            Selection::HandRange => Kind::Stepped(1, 36),
            Selection::BendRange => Kind::Stepped(0, 24),
            _ => Kind::Pick,
        }
    }

    /// The control's position 0..1 (a choice by its place in the list).
    pub(super) fn w_norm(&self, sel: Selection) -> f32 {
        let p = &self.params;
        match sel {
            Selection::Harmonics => p.harmonics.get(),
            Selection::Timbre => p.timbre.get(),
            Selection::Morph => p.morph.get(),
            Selection::Decay => p.decay.get(),
            Selection::Attack => p.attack.get(),
            Selection::Sustain => p.sustain.get(),
            Selection::Release => p.release.get(),
            Selection::Colour => p.colour.get(),
            Selection::ModRate(s) => ((p.mod_rate[s].get() / 0.05).max(1.0).ln() / 400f32.ln()).clamp(0.0, 1.0),
            Selection::ModDepth(s) => p.mod_depth[s].get(),
            Selection::ArpRate => ((p.arp.rate_hz.get() - 0.5) / 29.5).clamp(0.0, 1.0),
            Selection::Octave => (p.octave.load(Ordering::Relaxed) + 4) as f32 / 8.0,
            Selection::RollHeight => (p.roll_height.load(Ordering::Relaxed) - MIN_ROLL_HEIGHT) as f32 / (MAX_ROLL_HEIGHT - MIN_ROLL_HEIGHT) as f32,
            Selection::HandRange => (self.expr.hand_range - 1) as f32 / 35.0,
            Selection::BendRange => self.expr.bend_range as f32 / 24.0,
            _ => {
                let n = self.w_pick_count(sel).max(2);
                self.w_pick_index(sel) as f32 / (n - 1) as f32
            }
        }
    }

    /// Sets a slider from a position 0..1 (a stepped one to its nearest whole number, a choice to its nearest place).
    pub(super) fn w_set_norm(&mut self, sel: Selection, v: f32) {
        let v = v.clamp(0.0, 1.0);
        let p = Arc::clone(&self.params);
        match sel {
            Selection::Harmonics => p.harmonics.set(v),
            Selection::Timbre => p.timbre.set(v),
            Selection::Morph => p.morph.set(v),
            Selection::Decay => p.decay.set(v),
            Selection::Attack => p.attack.set(v),
            Selection::Sustain => p.sustain.set(v),
            Selection::Release => p.release.set(v),
            Selection::Colour => p.colour.set(v),
            Selection::ModRate(s) => p.mod_rate[s].set((0.05 * 400f32.powf(v)).clamp(0.05, 20.0)),
            Selection::ModDepth(s) => p.mod_depth[s].set(v),
            Selection::ArpRate => p.arp.rate_hz.set((0.5 + v * 29.5).clamp(0.5, 30.0)),
            Selection::Octave => p.octave.store((v * 8.0).round() as i32 - 4, Ordering::Relaxed),
            Selection::RollHeight => p.roll_height.store(MIN_ROLL_HEIGHT + (v * (MAX_ROLL_HEIGHT - MIN_ROLL_HEIGHT) as f32).round() as i32, Ordering::Relaxed),
            Selection::HandRange => self.expr.hand_range = 1 + (v * 35.0).round() as i32,
            Selection::BendRange => self.expr.bend_range = (v * 24.0).round() as i32,
            _ => {
                let n = self.w_pick_count(sel).max(2);
                self.w_set_pick(sel, (v * (n - 1) as f32).round() as usize);
            }
        }
    }

    pub(super) fn w_pick_count(&self, sel: Selection) -> usize {
        match sel {
            Selection::Engine => self.params.table().len(),
            Selection::Firmware => FIRMWARES.len(),
            Selection::ChordType => CHORD_TYPES.len(),
            Selection::ArpPattern => ARP_PATTERN_NAMES.len(),
            Selection::RootNote => 12,
            Selection::ScaleType => SCALE_TYPES.len(),
            Selection::AnalyzerType => ANALYZER_TYPE_NAMES.len(),
            Selection::ModTarget(_) => TARGET_COUNT as usize,
            Selection::StickX | Selection::StickY | Selection::HandL | Selection::HandR | Selection::ModWheel | Selection::Aftertouch | Selection::AudioIn => play::TARGETS.len(),
            _ => 2,
        }
    }

    pub(super) fn w_pick_index(&self, sel: Selection) -> usize {
        let p = &self.params;
        let tix = |t: Target| play::TARGETS.iter().position(|x| *x == t).unwrap_or(0);
        match sel {
            Selection::Engine => p.engine_index(),
            Selection::Firmware => p.firmware.load(Ordering::Relaxed) as usize % FIRMWARES.len(),
            Selection::VoiceMode => p.poly_mode.load(Ordering::Relaxed) as usize,
            Selection::EnvMode => (p.env_mode.load(Ordering::Relaxed) != 0) as usize,
            Selection::ChordMode => p.chord_mode.load(Ordering::Relaxed) as usize,
            Selection::ChordType => p.chord_type.load(Ordering::Relaxed) as usize % CHORD_TYPES.len(),
            Selection::OutputMode => p.out_solo.load(Ordering::Relaxed) as usize,
            Selection::ChordSize => self.expr.sevenths as usize,
            Selection::ArpOn => p.arp.enabled.load(Ordering::Relaxed) as usize,
            Selection::ArpPattern => p.arp.pattern.load(Ordering::Relaxed) as usize % ARP_PATTERN_NAMES.len(),
            Selection::RootNote => p.root_note.load(Ordering::Relaxed) as usize % 12,
            Selection::ScaleType => p.scale_type.load(Ordering::Relaxed) as usize % SCALE_TYPES.len(),
            Selection::RollVisible => p.roll_visible.load(Ordering::Relaxed) as usize,
            Selection::AnalyzerType => p.analyzer_type.load(Ordering::Relaxed) as usize % ANALYZER_TYPE_NAMES.len(),
            Selection::ModTarget(s) => p.mod_target[s].load(Ordering::Relaxed) as usize % TARGET_COUNT as usize,
            Selection::StickX => tix(self.expr.stick_x),
            Selection::StickY => tix(self.expr.stick_y),
            Selection::HandL => tix(self.expr.hand_l),
            Selection::HandR => tix(self.expr.hand_r),
            Selection::ModWheel => tix(self.expr.mod_wheel),
            Selection::Aftertouch => tix(self.expr.aftertouch),
            Selection::AudioIn => tix(self.expr.audio_in),
            Selection::Theremin => self.expr.theremin as usize,
            Selection::VelColour => self.expr.vel_colour as usize,
            _ => 0,
        }
    }

    pub(super) fn w_set_pick(&mut self, sel: Selection, i: usize) {
        let p = Arc::clone(&self.params);
        let t = |i: usize| play::TARGETS[i % play::TARGETS.len()];
        match sel {
            Selection::Engine => p.engine.store((i % p.table().len()) as u32, Ordering::Relaxed),
            Selection::Firmware => self.set_firmware(i as u32),
            Selection::VoiceMode => p.poly_mode.store(i == 1, Ordering::Relaxed),
            Selection::EnvMode => p.env_mode.store((i == 1) as u32, Ordering::Relaxed),
            Selection::ChordMode => p.chord_mode.store(i == 1, Ordering::Relaxed),
            Selection::ChordType => p.chord_type.store((i % CHORD_TYPES.len()) as u32, Ordering::Relaxed),
            Selection::OutputMode => p.out_solo.store(i == 1, Ordering::Relaxed),
            Selection::ChordSize => self.expr.sevenths = i == 1,
            Selection::ArpOn => p.arp.enabled.store(i == 1, Ordering::Relaxed),
            Selection::ArpPattern => p.arp.pattern.store((i % ARP_PATTERN_NAMES.len()) as u32, Ordering::Relaxed),
            Selection::RootNote => p.root_note.store((i % 12) as u32, Ordering::Relaxed),
            Selection::ScaleType => p.scale_type.store((i % SCALE_TYPES.len()) as u32, Ordering::Relaxed),
            Selection::RollVisible => p.roll_visible.store(i == 1, Ordering::Relaxed),
            Selection::AnalyzerType => p.analyzer_type.store((i % ANALYZER_TYPE_NAMES.len()) as u32, Ordering::Relaxed),
            Selection::ModTarget(s) => p.mod_target[s].store((i % TARGET_COUNT as usize) as u32, Ordering::Relaxed),
            Selection::StickX => self.expr.stick_x = t(i),
            Selection::StickY => self.expr.stick_y = t(i),
            Selection::HandL => self.expr.hand_l = t(i),
            Selection::HandR => self.expr.hand_r = t(i),
            Selection::ModWheel => self.expr.mod_wheel = t(i),
            Selection::Aftertouch => self.expr.aftertouch = t(i),
            Selection::AudioIn => self.expr.audio_in = t(i),
            Selection::Theremin => self.expr.theremin = i == 1,
            Selection::VelColour => self.expr.vel_colour = i == 1,
            _ => {}
        }
    }

    /// The names of the options of a choice, in capitals.
    pub(super) fn w_pick_names(&self, sel: Selection) -> Vec<String> {
        let up = |a: &[&str]| a.iter().map(|s| s.to_uppercase()).collect::<Vec<_>>();
        match sel {
            Selection::Engine => up(self.params.table().names),
            Selection::Firmware => up(&FIRMWARES),
            Selection::VoiceMode => up(&["Mono", "Poly"]),
            Selection::EnvMode => up(&["Synth", "Pluck"]),
            Selection::ChordMode | Selection::ArpOn | Selection::Theremin | Selection::VelColour => up(&["Off", "On"]),
            Selection::ChordType => CHORD_TYPES.iter().map(|c| c.0.to_uppercase()).collect(),
            Selection::OutputMode => up(&["Mix", "Solo"]),
            Selection::ChordSize => up(&["Triads", "7ths"]),
            Selection::ArpPattern => up(&ARP_PATTERN_NAMES),
            Selection::RootNote => up(&ROOT_NAMES),
            Selection::ScaleType => SCALE_TYPES.iter().map(|s| s.0.to_uppercase()).collect(),
            Selection::RollVisible => up(&["Hidden", "Shown"]),
            Selection::AnalyzerType => up(&["Spectrum", "Scope", "Level", "Pitch"]),
            Selection::ModTarget(_) => (0..TARGET_COUNT).map(|t| target_name(t).to_uppercase()).collect(),
            _ => play::TARGETS.iter().map(|t| t.name().to_uppercase()).collect(),
        }
    }

    /// The caption of a control in capitals.
    pub(super) fn w_label(&self, sel: Selection) -> String {
        match sel {
            Selection::Harmonics | Selection::Timbre | Selection::Morph => self.leaf_name(sel).to_uppercase(),
            Selection::ModTarget(s) => MOD_SLOT_NAMES[s].to_uppercase(),
            Selection::ModRate(s) => format!("{} RATE", MOD_SLOT_NAMES[s].to_uppercase()),
            Selection::ModDepth(s) => format!("{} DEPTH", MOD_SLOT_NAMES[s].to_uppercase()),
            Selection::Colour => "COLOUR".into(),
            Selection::Octave => "OCTAVE".into(),
            Selection::VoiceMode => "VOICE MODE".into(),
            Selection::EnvMode => "ENVELOPE".into(),
            Selection::ChordMode => "CHORD MODE".into(),
            Selection::ChordType => "CHORD TYPE".into(),
            Selection::ChordSize => "CHORD PADS".into(),
            Selection::OutputMode => "OUTPUT".into(),
            Selection::RollVisible => "PIANO ROLL".into(),
            Selection::RollHeight => "ROLL HEIGHT".into(),
            Selection::RootNote => "ROOT".into(),
            Selection::ScaleType => "SCALE".into(),
            Selection::AnalyzerType => "VIEW".into(),
            Selection::ArpOn => "ARP".into(),
            Selection::ArpPattern => "PATTERN".into(),
            Selection::ArpRate => "ARP RATE".into(),
            Selection::StickX => "STICK X".into(),
            Selection::StickY => "STICK Y".into(),
            Selection::HandL => "HAND L".into(),
            Selection::HandR => "HAND R".into(),
            Selection::ModWheel => "MOD WHEEL".into(),
            Selection::Aftertouch => "AFTERTOUCH".into(),
            Selection::Theremin => "THEREMIN".into(),
            Selection::HandRange => "HAND RANGE".into(),
            Selection::BendRange => "BEND RANGE".into(),
            Selection::VelColour => "VEL > COLOUR".into(),
            Selection::AudioIn => "AUDIO IN".into(),
            other => self.leaf_name(other).to_uppercase(),
        }
    }

    /// The value of a slider as the picture writes it.
    pub(super) fn w_slider_text(&self, sel: Selection) -> String {
        match sel {
            Selection::ModRate(s) => {
                let r = self.params.mod_rate[s].get();
                if r < 10.0 { format!("{r:.2}") } else { format!("{r:.1}") }
            }
            Selection::ArpRate => format!("{:.1}", self.params.arp.rate_hz.get()),
            Selection::Octave => format!("{:+}", self.params.octave.load(Ordering::Relaxed)),
            _ => self.leaf_value(sel),
        }
    }

    /// What the platter's readout says: the lit control and its value.
    pub(super) fn w_readout(&self) -> (String, String) {
        let sel = self.w.lit;
        let value = match self.w_kind(sel) {
            Kind::Pick => {
                let names = self.w_pick_names(sel);
                let i = self.w_pick_index(sel);
                let n = names.get(i).cloned().unwrap_or_default();
                if sel == Selection::Engine { format!("{:02} {}", i + 1, n) } else { n }
            }
            _ => self.w_slider_text(sel).to_uppercase(),
        };
        (self.w_label(sel), value)
    }

    /// A macro as it is heard now: the knob plus the modulators aimed at it, the outside CV and the play surface.
    pub(super) fn w_eff(&self, which: usize) -> f32 {
        let p = &self.params;
        let (base, ext) = match which {
            0 => (p.harmonics.get(), p.ext_harmonics.get()),
            1 => (p.timbre.get(), p.ext_timbre.get()),
            2 => (p.morph.get(), p.ext_morph.get()),
            3 => (p.decay.get(), p.ext_decay.get()),
            _ => (p.colour.get(), p.ext_colour.get()),
        };
        let mut off = 0.0;
        if which < 4 {
            for s in 0..NUM_MOD_SLOTS {
                if target_slot(p.mod_target[s].load(Ordering::Relaxed)) == Some(which) {
                    off += p.mod_depth[s].get() * p.mod_value[s].get();
                }
            }
        }
        (base + off + ext + p.perf[which].get()).clamp(0.0, 1.0)
    }

    /// Whether preset `i` is what the controls say now.
    pub(super) fn w_preset_on(&self, i: usize) -> bool {
        let (_, e, v) = PRESETS[i];
        let p = &self.params;
        let near = |a: f32, b: f32| (a - b).abs() < 0.006;
        p.engine_index() as u32 == e % p.table().len() as u32 && near(p.harmonics.get(), v[0]) && near(p.timbre.get(), v[1]) && near(p.morph.get(), v[2]) && near(p.decay.get(), v[3]) && near(p.colour.get(), v[4])
    }

    pub(super) fn w_apply_preset(&mut self, i: usize) {
        let (_, e, v) = PRESETS[i];
        let p = &self.params;
        p.engine.store(e % p.table().len() as u32, Ordering::Relaxed);
        p.harmonics.set(v[0]);
        p.timbre.set(v[1]);
        p.morph.set(v[2]);
        p.decay.set(v[3]);
        p.colour.set(v[4]);
        self.w.lit = Selection::Engine;
    }

    /// One step of a control from the dial or the D-pad.
    pub(super) fn w_nudge(&mut self, sel: Selection, delta: i32, fine: bool) {
        if delta == 0 {
            return;
        }
        match self.w_kind(sel) {
            Kind::Float => {
                let st = if fine { 0.004 } else { 0.02 } * delta.signum() as f32 * delta.abs().min(5) as f32;
                let v = self.w_norm(sel);
                self.w_set_norm(sel, v + st);
            }
            Kind::Stepped(lo, hi) => {
                let unit = if sel == Selection::RollHeight { 5.0 } else { 1.0 };
                let v = self.w_norm(sel) * (hi - lo) as f32 + lo as f32 + delta.signum() as f32 * unit;
                self.w_set_norm(sel, (v - lo as f32) / (hi - lo) as f32);
            }
            Kind::Pick => self.edit(sel, delta.signum()),
        }
    }

    /// A step of a choice by `d` places, round the list.
    pub(super) fn w_step(&mut self, sel: Selection, d: i32) {
        let n = self.w_pick_count(sel) as i32;
        let i = (self.w_pick_index(sel) as i32 + d).rem_euclid(n.max(1));
        self.w_set_pick(sel, i as usize);
    }

    pub(super) fn w_touch_pad(&self) -> Option<usize> {
        self.w.touch.then(|| pad_rank(TOUCH_RANK) as usize)
    }
}

// ------------------------------------------------------------------------------------------------ state

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Drag {
    Bar { x: f32, moved: bool },
    Nav { x: f32, s: f32 },
    Val { sel: Selection, x: f32, y: f32, v: f32, span: f32, across: bool, moved: bool },
    Xy,
    Note,
}

/// The play surface as the last frame saw it, for the pictures.
#[derive(Clone, Copy, Default, Debug)]
pub struct Live {
    pub stick: [f32; 2],
    pub hands: [f32; 2],
    pub bend: f32,
    pub wheel: f32,
    pub at: f32,
}

/// What the wide picture remembers between frames.
pub struct Wide {
    pub scroll: f32,
    pub target: f32,
    pub dark: bool,
    /// the control the platter, the dial and the arrows turn
    pub lit: Selection,
    pub(super) drag: Option<Drag>,
    pub(super) down: bool,
    /// the modulator the RATE picture shows
    pub slot: usize,
    /// HOME's picture or the NOTE key is held: the pad rank `TOUCH_RANK` sounds
    pub touch: bool,
    pub secs: f32,
    pub live: Live,
    pub(super) last_tap: Option<(Selection, f32)>,
    pub(super) ride: Ride,
    pub(super) pick_anchor: Option<f64>,
    pub(super) pick_acc: f64,
    pub motor: Motor,
    /// where the theme is kept (None: not kept)
    pub dir: Option<std::path::PathBuf>,
}

/// a double tap is two taps this close together (seconds)
const DOUBLE_TAP: f32 = 0.45;

impl Wide {
    pub fn new(dark: bool, dir: Option<std::path::PathBuf>) -> Wide {
        Wide {
            scroll: 0.0,
            target: 0.0,
            dark,
            lit: Selection::Engine,
            drag: None,
            down: false,
            slot: 0,
            touch: false,
            secs: 0.0,
            live: Live::default(),
            last_tap: None,
            ride: Ride::new(),
            pick_anchor: None,
            pick_acc: 0.0,
            motor: Motor::OFF,
            dir,
        }
    }
    pub fn screen(&self) -> usize {
        ((self.target / W as f32).round().max(0.0) as usize).min(N - 1)
    }
    pub fn goto(&mut self, sc: usize) {
        self.target = sc.min(N - 1) as f32 * W as f32;
    }
    /// Jumps with no travel (the rest picture, the tests).
    pub fn snap(&mut self, sc: usize) {
        self.goto(sc);
        self.scroll = self.target;
    }
    pub fn moving(&self) -> bool {
        (self.target - self.scroll).abs() > 0.5
    }
    /// One frame of the travel: eases toward the target unless a finger is on the bar or the background.
    pub fn glide(&mut self) {
        if matches!(self.drag, Some(Drag::Bar { moved: true, .. }) | Some(Drag::Nav { .. })) {
            return;
        }
        if (self.target - self.scroll).abs() > 0.5 {
            self.scroll += (self.target - self.scroll) * 0.22;
        } else {
            self.scroll = self.target;
        }
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}

/// Whether the machine is in dark mode (macOS), for the first run. `PLAITS_THEME=dark|light` (or `PORTAMAX_THEME`) overrides it.
pub fn system_dark() -> bool {
    for k in ["PLAITS_THEME", "PORTAMAX_THEME"] {
        if let Ok(t) = std::env::var(k) {
            return t.eq_ignore_ascii_case("dark");
        }
    }
    #[cfg(all(target_os = "macos", not(test)))]
    {
        if let Ok(o) = std::process::Command::new("defaults").args(["read", "-g", "AppleInterfaceStyle"]).output() {
            return String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("dark");
        }
    }
    false
}

/// The kept theme of a folder: `Some(true)` dark, `Some(false)` light, `None` when none is kept.
pub fn load_theme(dir: &std::path::Path) -> Option<bool> {
    match std::fs::read_to_string(dir.join("theme.txt")).ok()?.trim() {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    }
}

pub fn save_theme(dir: &std::path::Path, dark: bool) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join("theme.txt"), if dark { "dark\n" } else { "light\n" });
}

impl PlaitsApp {
    /// Turns the wide picture on: the theme is the kept one, else the system's. `persist`: keep it in this app's saves folder.
    pub fn set_wide(&mut self, on: bool, dir: Option<std::path::PathBuf>) {
        self.wide_on = on;
        if let Some(d) = &dir {
            if let Some(dark) = load_theme(d) {
                self.w.dark = dark;
            } else {
                self.w.dark = system_dark();
            }
        } else {
            self.w.dark = system_dark();
        }
        self.w.dir = dir;
    }

    pub fn w_set_dark(&mut self, dark: bool) {
        self.w.dark = dark;
        if let Some(d) = &self.w.dir {
            save_theme(d, dark);
        }
    }

    /// The folder of this app's wide settings (its own saves folder; a copy of the app keeps its own).
    pub(super) fn w_dir() -> std::path::PathBuf {
        crate::app::play_kit::saves_root().join(crate::util::instance::save_key("plaits"))
    }

    // -------------------------------------------------------------------------------------------- the touch

    /// A finger in window pixels; `(-1, -1)` is the lift. Always true: the whole window answers.
    pub(crate) fn pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        if x < 0.0 || y < 0.0 {
            self.w_up();
        } else if !self.w.down {
            self.w.down = true;
            self.w_down(x, y);
        } else {
            self.w_move(x, y);
        }
        true
    }

    pub(crate) fn wide_zones(&self, sc: usize) -> Vec<(Rect, Hit)> {
        zones(sc, self.params.table().len(), self.params.engine_index())
    }

    fn w_down(&mut self, x: f32, y: f32) {
        if y >= BAR_Y as f32 {
            let k = bar_segment(x);
            self.w.goto(k);
            self.w.drag = Some(Drag::Bar { x, moved: false });
            return;
        }
        if THEME_RECT.contains(x, y) {
            let d = !self.w.dark;
            self.w_set_dark(d);
            return;
        }
        if NOTE_RECT.contains(x, y) {
            self.w.touch = true;
            self.w.drag = Some(Drag::Note);
            return;
        }
        let scroll = self.w.scroll;
        let sc = (((x + scroll) / W as f32).floor().max(0.0) as usize).min(N - 1);
        let lx = x + scroll - (sc * W as usize) as f32;
        for (r, h) in self.wide_zones(sc) {
            if r.contains(lx, y) {
                self.w_hit(h, r, lx, y, x);
                return;
            }
        }
        self.w.drag = Some(Drag::Nav { x, s: scroll });
    }

    /// True when this is the second tap of a double tap on `sel` (and then puts the control back to its default).
    fn w_double(&mut self, sel: Selection) -> bool {
        if let Some((ls, at)) = self.w.last_tap {
            if ls == sel && self.w.secs >= at && self.w.secs - at < DOUBLE_TAP {
                self.w.last_tap = None;
                self.reset(sel);
                return true;
            }
        }
        false
    }

    fn w_hit(&mut self, h: Hit, r: Rect, lx: f32, y: f32, x: f32) {
        match h {
            Hit::Slide(sel, span, across) => {
                self.w.lit = sel;
                if !self.w_double(sel) {
                    self.w.drag = Some(Drag::Val { sel, x, y, v: self.w_norm(sel), span, across, moved: false });
                }
            }
            Hit::Set(sel, i) => {
                self.w.lit = sel;
                self.w_set_pick(sel, i);
            }
            Hit::Step(sel) => {
                self.w.lit = sel;
                let d = if lx < r.x as f32 + r.w as f32 / 2.0 { -1 } else { 1 };
                self.w_step(sel, d);
            }
            Hit::Engine(q) => {
                self.w.lit = Selection::Engine;
                self.w_set_pick(Selection::Engine, q);
            }
            Hit::Preset(i) => self.w_apply_preset(i),
            Hit::Xy => {
                self.w.lit = Selection::Harmonics;
                self.w.touch = true;
                self.w.drag = Some(Drag::Xy);
                self.w_xy(lx, y);
            }
        }
    }

    /// HOME's picture: Harmonics across, Timbre up.
    fn w_xy(&mut self, lx: f32, y: f32) {
        let h = ((lx - XY_RECT.x as f32) / XY_RECT.w as f32).clamp(0.0, 1.0);
        let t = 1.0 - ((y - XY_RECT.y as f32) / XY_RECT.h as f32).clamp(0.0, 1.0);
        self.params.harmonics.set(h);
        self.params.timbre.set(t);
    }

    fn w_move(&mut self, x: f32, y: f32) {
        let Some(d) = self.w.drag else { return };
        match d {
            Drag::Bar { x: x0, moved } => {
                let moved = moved || (x - x0).abs() > 6.0;
                if moved {
                    let s = bar_scroll(x);
                    self.w.scroll = s;
                    self.w.target = s;
                }
                self.w.drag = Some(Drag::Bar { x: x0, moved });
            }
            Drag::Nav { x: x0, s } => {
                let v = (s - (x - x0)).clamp(0.0, MAX_SCROLL);
                self.w.scroll = v;
                self.w.target = v;
            }
            Drag::Val { sel, x: x0, y: y0, v, span, across, moved } => {
                let delta = if across { (x - x0) / span } else { (y0 - y) / span };
                self.w_set_norm(sel, v + delta);
                let moved = moved || (x - x0).abs() > 5.0 || (y - y0).abs() > 5.0;
                self.w.drag = Some(Drag::Val { sel, x: x0, y: y0, v, span, across, moved });
            }
            Drag::Note => {}
            Drag::Xy => {
                let (sc, scroll) = (self.w.screen(), self.w.scroll);
                if sc == S_HOME && self.w.touch && XY_RECT.contains(x + scroll, y) {
                    self.w_xy(x + scroll, y);
                }
            }
        }
    }

    fn w_up(&mut self) {
        match self.w.drag.take() {
            Some(Drag::Xy) | Some(Drag::Note) => self.w.touch = false,
            Some(Drag::Bar { moved: false, .. }) => {}
            Some(Drag::Bar { .. }) | Some(Drag::Nav { .. }) => {
                self.w.target = (self.w.scroll / W as f32).round() * W as f32;
            }
            Some(Drag::Val { sel, moved, .. }) => {
                if !moved {
                    self.w.last_tap = Some((sel, self.w.secs));
                }
            }
            None => {}
        }
        self.w.down = false;
    }

    // -------------------------------------------------------------------------------------------- the hardware

    /// The platter turns the lit control, relative: a choice or a stepped value a notch at a time, the rest by how far it
    /// turns (half the range a turn, a fifth of that with L1); the motor feels the notches.
    pub(crate) fn w_ride_platter(&mut self, r: &Reading, fine: bool) {
        let sel = self.w.lit;
        if !r.present {
            self.w.motor = Motor::OFF;
            self.w.pick_anchor = None;
            return;
        }
        match self.w_kind(sel) {
            Kind::Float => {
                let t = RideTarget { id: sel_id(sel), min: 0.0, max: 1.0, per_turn: 0.5, detent: None };
                let cur = self.w_norm(sel);
                if let Some(v) = self.w.ride.step(r, &t, cur, fine, 1.0 / 60.0) {
                    self.w_set_norm(sel, v);
                }
                self.w.motor = self.w.ride.motor(r, &t, fine);
            }
            kind => {
                let count = match kind {
                    Kind::Stepped(lo, hi) => (hi - lo).clamp(12, 36) as f64,
                    _ => 12.0,
                };
                let notch = std::f64::consts::TAU / count;
                if r.touched {
                    if let Some(a) = self.w.pick_anchor {
                        self.w.pick_acc += (r.angle - a) * if fine { FINE as f64 } else { 1.0 };
                    }
                    self.w.pick_anchor = Some(r.angle);
                    while self.w.pick_acc >= notch {
                        self.w_nudge(sel, 1, false);
                        self.w.pick_acc -= notch;
                    }
                    while self.w.pick_acc <= -notch {
                        self.w_nudge(sel, -1, false);
                        self.w.pick_acc += notch;
                    }
                } else {
                    self.w.pick_anchor = None;
                    self.w.pick_acc = 0.0;
                }
                self.w.motor = Motor::feel(Haptic::Detents { count: count as u16, strength: 1.5 }, TORQUE_LIMIT);
            }
        }
    }

    /// One frame of the hardware for the wide picture: the platter, R1, K1, K2 and the D-pad. Returns the input the rest
    /// of the app (the pad layers, the expression, the notes) is to see: what the picture used is taken out of it.
    pub(crate) fn w_tick(&mut self, input: &Input) -> Input {
        self.w.secs += 1.0 / 60.0;
        self.w.glide();
        let sc = self.w.screen();
        self.w.live = Live { stick: input.stick, hands: input.hands, bend: input.pitch_bend, wheel: input.mod_wheel, at: input.aftertouch };
        self.w_ride_platter(&input.platter, input.shoulders[0]);
        if input.shoulder_press[1] {
            self.w.goto((sc + 1) % N);
        }
        if input.knob1_press {
            self.w.goto(S_HOME);
        }
        if input.knob1 != 0 {
            let d = input.knob1.signum();
            self.w.goto((sc as i32 + d).clamp(0, N as i32 - 1) as usize);
        }
        if input.navigation_steps != 0 {
            // the D-pad walks the controls of the screen and goes on to the next screen when it runs off the end
            let list = lit_list(sc);
            let d = input.navigation_steps.signum();
            match list.iter().position(|p| *p == self.w.lit) {
                None => {
                    if let Some(&p) = if d > 0 { list.first() } else { list.last() } {
                        self.w.lit = p;
                    }
                }
                Some(at) => {
                    let f = at as i32 + d;
                    if f < 0 || f >= list.len() as i32 {
                        let next = (sc as i32 + d).clamp(0, N as i32 - 1) as usize;
                        self.w.goto(next);
                        let l = lit_list(next);
                        if let Some(&p) = if d > 0 { l.first() } else { l.last() } {
                            self.w.lit = p;
                        }
                    } else {
                        self.w.lit = list[f as usize];
                    }
                }
            }
        }
        if input.knob2 != 0 {
            self.w_nudge(self.w.lit, input.knob2, input.shoulders[0]);
        }
        if input.knob2_press {
            self.reset(self.w.lit);
        }
        match self.w.lit {
            Selection::ModRate(i) | Selection::ModDepth(i) | Selection::ModTarget(i) => self.w.slot = i,
            _ => {}
        }
        // the pad layers and the expression see everything else
        let mut out = *input;
        out.shoulder_press[1] = false;
        out.shoulders[0] = false;
        out.knob1 = 0;
        out.knob2 = 0;
        out.knob1_press = false;
        out.knob2_press = false;
        out.navigation_steps = 0;
        out.nav_x = 0;
        out
    }

    /// The whole window: the screens at the view and the bar under them, as RGBA.
    pub(crate) fn paint_wide(&mut self, _view_x: i32) -> Vec<u8> {
        use crate::apps::pedalboard::canvas::Canvas;
        let pal = if self.w.dark { super::wide_draw::DARK } else { super::wide_draw::LIGHT };
        let mut out = Canvas::new(W as usize, H as usize);
        out.fill(pal.paper);
        let sc = self.w.scroll.clamp(0.0, MAX_SCROLL);
        let a = (sc / W as f32).floor() as usize;
        let off = (sc - a as f32 * W as f32).round() as i32;
        for (k, s) in [a, a + 1].into_iter().enumerate() {
            if s >= N || (k == 1 && off == 0) {
                continue;
            }
            let mut page = Canvas::new(W as usize, H as usize);
            self.w_draw_screen(s, &mut page, &pal);
            let dx = k as i32 * W - off;
            for y in 0..H {
                let (x0, x1) = (dx.max(0), (dx + W).min(W));
                if x1 <= x0 {
                    break;
                }
                let src = ((y * W + (x0 - dx)) * 4) as usize;
                let dst = ((y * W + x0) * 4) as usize;
                let n = ((x1 - x0) * 4) as usize;
                out.px[dst..dst + n].copy_from_slice(&page.px[src..src + n]);
            }
        }
        self.w_draw_frame(&mut out, &pal);
        out.px
    }
}

/// A stable number for a control, for the platter's memory of which control it is on.
pub fn sel_id(sel: Selection) -> usize {
    match sel {
        Selection::ModTarget(s) => 1000 + s,
        Selection::ModRate(s) => 2000 + s,
        Selection::ModDepth(s) => 3000 + s,
        other => {
            // the simple ones by where the list of choices puts them
            let all = [
                Selection::Engine, Selection::Harmonics, Selection::Timbre, Selection::Morph, Selection::Decay, Selection::Octave, Selection::VoiceMode, Selection::EnvMode, Selection::ChordMode,
                Selection::ChordType, Selection::OutputMode, Selection::Attack, Selection::Sustain, Selection::Release, Selection::RollVisible, Selection::RollHeight, Selection::RootNote,
                Selection::ScaleType, Selection::AnalyzerType, Selection::ArpOn, Selection::ArpPattern, Selection::ArpRate, Selection::Colour, Selection::StickX, Selection::StickY,
                Selection::HandL, Selection::HandR, Selection::Theremin, Selection::HandRange, Selection::BendRange, Selection::VelColour, Selection::ModWheel, Selection::Aftertouch,
                Selection::AudioIn, Selection::ChordSize, Selection::Firmware,
            ];
            all.iter().position(|s| *s == other).unwrap_or(0)
        }
    }
}

/// The segment of the bar at x.
pub fn bar_segment(x: f32) -> usize {
    (((x - SEG_X as f32) / SEG_W as f32).floor().max(0.0) as usize).min(N - 1)
}

/// The view that puts the bracket of the bar at x.
pub fn bar_scroll(x: f32) -> f32 {
    ((x - SEG_X as f32 - SEG_W as f32 / 2.0) / (SEG_W as f32 * (N - 1) as f32) * MAX_SCROLL).clamp(0.0, MAX_SCROLL)
}
