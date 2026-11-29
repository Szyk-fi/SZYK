//! DREAD on the wide canvas, the obelisk slide: one long picture of sixteen screens of 800 px (HOME, PRESETS, VOICE,
//! ARP, OSC A, OSC B, TEXTURE, FILTER, SHAPE, ENV, LFO, MATRIX, MTX 2, ECHO, HALL, OUT) in two themes, light and dark.
//! The look is the mock `claude/rove-dread-mockup-29nov.html`: chamfered slabs for sliders (vertical, relative drag;
//! the choice controls are amber and step on a tap), HOME a monolith with 32 live hairlines from the real analyser
//! between two constructivist wedges and a ring, and a picture on every slider page of what its sliders change.
//!
//! The app owns the whole 800 x 432 window, so it asks the shell for no chrome (`App::wide_modal`) and draws its own
//! bottom bar: position only (sixteen segments, a thumb, the section names). It also keeps the platter (`App::platter`):
//! the platter turns the lit value, relative, with L1 for fine; the view is moved with the bar, a finger on the
//! background, R1 and K1. Flat colours only, nothing smaller than 14 px.
//!
//! `wide_draw.rs` has the palettes, the shapes and the page pictures; this file the state, the geometry (one list of
//! hit zones the touch and the tests read), the screens and the touch. The old 800 x 480 picture (`ui.rs`) stays behind
//! the "Layout" setting (Classic).

use super::browse::Browse;
use super::engine::Shared;
use super::params::*;
use super::ui::{chain_active, CHAIN};
use super::viz::Viz;
use super::wide_draw::*;
use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::apps::podcast::ride::{Ride, Target, FINE, TORQUE_LIMIT};
use crate::platter::{Haptic, Motor, Reading};
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::{PI, TAU};

pub const W: i32 = 800;
pub const H: i32 = 432;
pub const N: usize = 16;
pub const MAX_SCROLL: f32 = ((N - 1) as i32 * W) as f32;
/// the width of a section segment of the bar
pub const SW: f32 = 50.0;

pub const S_HOME: usize = 0;
pub const S_PRESETS: usize = 1;
pub const S_VOICE: usize = 2;
pub const S_ARP: usize = 3;
pub const S_OSCA: usize = 4;
pub const S_OSCB: usize = 5;
pub const S_TEXTURE: usize = 6;
pub const S_FILTER: usize = 7;
pub const S_SHAPE: usize = 8;
pub const S_ENV: usize = 9;
pub const S_LFO: usize = 10;
pub const S_MATRIX: usize = 11;
pub const S_MTX2: usize = 12;
pub const S_ECHO: usize = 13;
pub const S_HALL: usize = 14;
pub const S_OUT: usize = 15;

pub const SECTIONS: [&str; N] = ["HOME", "PRESETS", "VOICE", "ARP", "OSC A", "OSC B", "TEXTURE", "FILTER", "SHAPE", "ENV", "LFO", "MATRIX", "MTX 2", "ECHO", "HALL", "OUT"];
static PANELS: [Panel; N] = {
    let mut p = [Panel { name: "", width: W }; N];
    let mut i = 0;
    while i < N {
        p[i].name = SECTIONS[i];
        i += 1;
    }
    p
};
/// The sixteen screens as the shell sees them: 800 px each with no gap and no margin (nothing of a neighbour shows at
/// rest), so the shell's own strips never appear; the app asks for no chrome anyway.
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

// ------------------------------------------------------------------------------------------------ geometry

pub const HEADER_H: i32 = 56;
/// the bar: its rule, the readout line, the segments and the names
pub const BAR_RULE: i32 = 358;
pub const READOUT_Y: i32 = 376;
pub const SEG_Y: i32 = 384;
pub const SEG_H: i32 = 20;
/// a press at or below this is on the bar (above the names it grabs the thumb, on the names it jumps)
pub const BAR_HIT: i32 = 378;
pub const NAMES_HIT: i32 = 406;

pub const SLAB_Y: f32 = 64.0;
pub const SLAB_H: f32 = 200.0;
const VALUE_Y: i32 = 292;
const NAME_Y: i32 = 312;
const UNDER_Y: i32 = 334;

pub const VIEWS: [&str; 5] = ["MONOLITH", "SCOPE", "PHASE", "SPIRAL", "PARTICLES"];
pub const PRESETS_PER_PAGE: usize = 16;

/// The words under each slider page's title.
pub fn describe(sc: usize) -> &'static str {
    match sc {
        S_VOICE => "How the voices play. Mode, glide, drift, and the scale the pads follow.",
        S_ARP => "Eight patterns, six directions. The arp mode steps these.",
        S_OSCA => "Unison bank A: wave, detune, table, PW, FM.",
        S_OSCB => "Unison bank B, with its own tune.",
        S_TEXTURE => "Sub, noise, the formant choir and the struck metal.",
        S_FILTER => "Two filters. The second is a formant or comb.",
        S_SHAPE => "Drive, fold, grit and the sub-harmonic impact.",
        S_ENV => "Amp, filter and mod envelopes, up to two minutes.",
        S_LFO => "Two LFOs and the slow random evolve.",
        S_ECHO => "Ensemble and the tempo-synced delay.",
        S_HALL => "The hall and the shimmering abyss.",
        _ => "",
    }
}

/// The controls of a screen in the order the D-pad walks them (parameter indices). Matrix screens list the amounts.
pub fn lit_list(sc: usize) -> Vec<usize> {
    let ps: &[P] = match sc {
        S_HOME => &MACROS,
        S_VOICE => &[P::Level, P::Mode, P::Voices, P::Glide, P::Transpose, P::Drift, P::Scale, P::Root],
        S_ARP => &[P::Octave, P::ArpRate, P::ArpDir, P::ArpOct, P::ArpGate, P::ArpPattern, P::ArpSwing],
        S_OSCA => &[P::AWave, P::ALevel, P::AVoices, P::ADetune, P::ASpread, P::ATable, P::APw, P::AFm, P::AFmRatio, P::AOct],
        S_OSCB => &[P::BWave, P::BLevel, P::BVoices, P::BDetune, P::BSpread, P::BTable, P::BPw, P::BFm, P::BFmRatio, P::BOct, P::BTune],
        S_TEXTURE => &[P::SubLevel, P::SubOct, P::NoiseLevel, P::NoiseColor, P::ChoirLevel, P::Vowel, P::ChoirShift, P::MetalLevel, P::MetalDecay, P::MetalTone, P::MetalOct],
        S_FILTER => &[P::FiltMode, P::Cutoff, P::Reso, P::FiltEnv, P::KeyTrack, P::FiltDrive, P::F2Mode, P::F2Freq, P::F2Res, P::F2Mix],
        S_SHAPE => &[P::Drive, P::Fold, P::GritBits, P::GritRate, P::GritMix, P::Impact],
        S_ENV => &[P::AmpA, P::AmpD, P::AmpS, P::AmpR, P::FltA, P::FltD, P::FltS, P::FltR, P::ModA, P::ModD, P::ModS, P::ModR],
        S_LFO => &[P::Lfo1Rate, P::Lfo1Shape, P::Lfo1Sync, P::Lfo2Rate, P::Lfo2Shape, P::EvolveRate],
        S_ECHO => &[P::EnsMix, P::EnsDepth, P::EnsRate, P::DlyMix, P::DlyTime, P::DlyFdbk, P::DlyTone, P::DlySpread],
        S_HALL => &[P::HallMix, P::HallDecay, P::HallSize, P::HallDamp, P::HallPre, P::HallFreeze, P::AbyssMix, P::AbyssDecay, P::AbyssShimmer, P::AbyssPitch, P::AbyssFreeze],
        S_OUT => &[P::SpecFreeze, P::SpecMix, P::Width, P::Ceiling],
        S_MATRIX => return (0..6).map(|s| mx(s, 2)).collect(),
        S_MTX2 => return (6..12).map(|s| mx(s, 2)).collect(),
        _ => &[],
    };
    ps.iter().map(|p| ix(*p)).collect()
}

/// The x of the centre of slab `i` of `n` on a slider page.
pub fn col_x(i: usize, n: usize) -> f32 {
    250.0 + col_sp(n) * (i as f32 + 0.5)
}
fn col_sp(n: usize) -> f32 {
    (520.0 / n as f32).min(76.0)
}
fn col_pw(n: usize) -> f32 {
    (col_sp(n) * 0.62).min(40.0)
}
/// the four slabs of OUT
fn out_x(i: usize) -> f32 {
    60.0 + i as f32 * 78.0
}
/// a slot's rows on the matrix screens
pub fn slot_y(r: usize) -> i32 {
    82 + r as i32 * 43
}
pub const MX_ROW_H: i32 = 38;
fn chain_rect(k: usize) -> Rect {
    Rect::new(400 + (k % 2) as i32 * 190, 80 + (k / 2) as i32 * 36, 182, 32)
}
fn cat_rect(k: usize) -> Rect {
    Rect::new(24 + (k % 2) as i32 * 86, 80 + (k / 2) as i32 * 34, 80, 30)
}
fn preset_rect(k: usize) -> Rect {
    Rect::new(204 + (k % 4) as i32 * 144, 80 + (k / 4) as i32 * 56, 136, 50)
}
fn pbtn_rect(k: usize) -> Rect {
    Rect::new(204 + k as i32 * 96, 306, 90, 38)
}
pub(super) const SAVE_RECT: Rect = Rect::new(24, 294, 166, 38);
pub(super) const THEME_RECT: Rect = Rect::new(596, 4, 48, 48);
pub(super) const PREV_RECT: Rect = Rect::new(340, 4, 48, 36);
pub(super) const FAV_RECT: Rect = Rect::new(392, 4, 60, 36);
pub(super) const NEXT_RECT: Rect = Rect::new(456, 4, 48, 36);
pub(super) const HERO_RECT: Rect = Rect::new(0, 58, 800, 196);
const MACRO_Y: i32 = 258;

/// What a touch can land on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Theme,
    Prev,
    Next,
    FavBar,
    Name,
    Hero,
    /// a slider: its parameter, and the height of the drag that spans its whole range (0: the label under it, which
    /// lights it without moving it)
    Slab(usize, f32),
    Macro(usize),
    Cat(usize),
    /// a preset of the filtered list by its position
    Preset(usize),
    PgUp,
    PgDn,
    Random,
    Init,
    FavCur,
    Audition,
    Save,
    Src(usize, i32),
    Dst(usize, i32),
    Amt(usize),
    Chain(usize),
}

/// What the zones need to know of the app.
pub struct Zoning {
    pub chips: usize,
    pub list_len: usize,
    pub page_start: usize,
}

/// Every place on screen `sc` that answers a touch, in the screen's own coordinates, first match wins.
pub fn zones(sc: usize, z: &Zoning) -> Vec<(Rect, Hit)> {
    let mut v: Vec<(Rect, Hit)> = Vec::new();
    match sc {
        S_HOME => {
            for (i, p) in MACROS.iter().enumerate() {
                v.push((Rect::new(24 + i as i32 * 152, MACRO_Y, 140, 82), Hit::Macro(ix(*p))));
            }
            v.push((HERO_RECT, Hit::Hero));
        }
        S_PRESETS => {
            for k in 0..z.chips.min(12) {
                v.push((cat_rect(k), Hit::Cat(k)));
            }
            v.push((SAVE_RECT, Hit::Save));
            for k in 0..PRESETS_PER_PAGE {
                if z.page_start + k < z.list_len {
                    v.push((preset_rect(k), Hit::Preset(z.page_start + k)));
                }
            }
            for (k, h) in [Hit::PgUp, Hit::PgDn, Hit::Random, Hit::Init, Hit::FavCur, Hit::Audition].into_iter().enumerate() {
                v.push((pbtn_rect(k), h));
            }
        }
        S_MATRIX | S_MTX2 => {
            let off = if sc == S_MATRIX { 0 } else { 6 };
            for r in 0..6 {
                let (s, y) = (off + r, slot_y(r));
                v.push((Rect::new(56, y, 200, MX_ROW_H), Hit::Src(s, 0)));
                v.push((Rect::new(292, y, 200, MX_ROW_H), Hit::Dst(s, 0)));
                v.push((Rect::new(500, y, 276, MX_ROW_H), Hit::Amt(s)));
            }
        }
        S_OUT => {
            for (k, p) in lit_list(sc).into_iter().enumerate() {
                let cx = out_x(k) as i32;
                v.push((Rect::new(cx - 34, 76, 68, 112), Hit::Slab(p, 94.0)));
                v.push((Rect::new(cx - 34, 188, 68, 64), Hit::Slab(p, 0.0)));
            }
            for k in 0..CHAIN.len() {
                v.push((chain_rect(k), Hit::Chain(k)));
            }
        }
        _ => {
            let ps = lit_list(sc);
            let n = ps.len();
            for (i, p) in ps.into_iter().enumerate() {
                let (cx, sp) = (col_x(i, n), col_sp(n));
                let x = (cx - sp / 2.0).round() as i32;
                v.push((Rect::new(x, 58, sp as i32, 212), Hit::Slab(p, SLAB_H)));
                v.push((Rect::new(x, 270, sp as i32, 74), Hit::Slab(p, 0.0)));
            }
        }
    }
    v
}

/// Which preset page the list is on.
pub fn page_of(start: usize) -> usize {
    start / PRESETS_PER_PAGE
}

// ------------------------------------------------------------------------------------------------ state

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Drag {
    Bar,
    Nav { x: f32, s: f32 },
    Hero { x: f32, y: f32, note: u8, moved: bool },
    Val { p: usize, x: f32, y: f32, v: f32, h: f32, across: bool, moved: bool },
    Slot { p: usize, x: f32, v: f32 },
}

/// What the wide picture remembers between frames.
pub struct Wide {
    /// the view: canvas x of the window's left edge, and where it is going
    pub scroll: f32,
    pub target: f32,
    pub dark: bool,
    /// the control the platter, the arrows and K2 turn (a parameter index)
    pub lit: usize,
    pub(super) drag: Option<Drag>,
    pub(super) down: bool,
    /// HOME: the view of the monolith (0 monolith, 1 scope, 2 phase, 3 spiral, 4 particles)
    pub view: usize,
    pub hero_note: Option<u8>,
    pub(super) last_tap: Option<(usize, f32)>,
    pub(super) ride: Ride,
    pub(super) pick_anchor: Option<f64>,
    pub(super) pick_acc: f64,
    pub motor: Motor,
    resp: Vec<f32>,
    resp_key: [f32; 5],
}

impl Wide {
    pub fn new(dark: bool) -> Wide {
        Wide {
            scroll: 0.0,
            target: 0.0,
            dark,
            lit: ix(P::Level),
            drag: None,
            down: false,
            view: 0,
            hero_note: None,
            last_tap: None,
            ride: Ride::new(),
            pick_anchor: None,
            pick_acc: 0.0,
            motor: Motor::OFF,
            resp: vec![0.0; 72],
            resp_key: [-1.0; 5],
        }
    }
    /// The screen the view is heading for.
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
        if matches!(self.drag, Some(Drag::Bar) | Some(Drag::Nav { .. })) {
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
    /// Remeasures the filter's curve when its controls have moved.
    pub fn update_resp(&mut self, sh: &Shared, sr: f32) {
        let key = [sh.n(ix(P::Cutoff)), sh.n(ix(P::Reso)), sh.n(ix(P::FiltMode)), sh.n(ix(P::FiltDrive)), sr];
        if key != self.resp_key {
            self.resp_key = key;
            self.resp = super::ui::filter_response(sh, sr);
        }
    }
}

/// Whether the machine is in dark mode (macOS), for the first run. `DREAD_THEME=dark|light` overrides it.
pub fn system_dark() -> bool {
    if let Ok(t) = std::env::var("DREAD_THEME") {
        return t.eq_ignore_ascii_case("dark");
    }
    #[cfg(all(target_os = "macos", not(test)))]
    {
        if let Ok(o) = std::process::Command::new("defaults").args(["read", "-g", "AppleInterfaceStyle"]).output() {
            return String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("dark");
        }
    }
    false
}

// ------------------------------------------------------------------------------------------------ what a picture shows

/// Everything one frame of the picture reads.
pub struct Cx<'a> {
    pub p: Pal,
    pub sh: &'a Shared,
    pub br: &'a Browse,
    pub viz: &'a Viz,
    pub blist: &'a [usize],
    pub bscroll: usize,
    pub status: &'a str,
    pub secs: f32,
    pub w: &'a Wide,
}

fn fit(s: &str, face: Face, track: f32, max: i32) -> String {
    ui_kit::elide(s, face, track, max)
}

/// The caption of a parameter: its label in capitals, a matrix amount as "SLOT 3 AMOUNT".
pub fn name_of(p: usize) -> String {
    if p >= MATRIX && (p - MATRIX) % 3 == 2 {
        return format!("SLOT {} AMOUNT", (p - MATRIX) / 3 + 1);
    }
    defs()[p].label.to_uppercase()
}

fn ctext(c: &mut Canvas, s: &str, cx: i32, y: i32, face: Face, col: u32, track: f32) {
    txt(c, s, cx, y, face, col, 0, track);
}

fn outline(c: &mut Canvas, r: Rect, t: i32, col: u32) {
    c.rect(r.x, r.y, r.w, t, col);
    c.rect(r.x, r.y + r.h - t, r.w, t, col);
    c.rect(r.x, r.y, t, r.h, col);
    c.rect(r.x + r.w - t, r.y, t, r.h, col);
}

/// A flat button: ink when on, paper with an ink frame when off.
fn button(c: &mut Canvas, p: &Pal, r: Rect, label: &str, on: bool, frame: i32) {
    c.rect(r.x, r.y, r.w, r.h, if on { p.ink } else { p.paper });
    outline(c, r, frame, p.ink);
    let s = fit(label, Face::S14, 1.0, r.w - 8);
    ctext(c, &s, r.x + r.w / 2, r.y + r.h / 2 + 5, Face::S14, if on { p.paper } else { p.ink }, 1.0);
}

/// A bold look for a lit number: the same face drawn twice a pixel apart.
fn bold(c: &mut Canvas, s: &str, x: i32, y: i32, face: Face, col: u32, lit: bool) {
    ctext(c, s, x, y, face, col, 0.0);
    if lit {
        ctext(c, s, x + 1, y, face, col, 0.0);
    }
}

// ------------------------------------------------------------------------------------------------ the screens

/// Screen `sc` drawn on an 800 x 432 canvas of its own (paper ground).
pub fn draw_screen(cx: &Cx, sc: usize, c: &mut Canvas) {
    c.fill(cx.p.paper);
    match sc {
        S_HOME => draw_home(cx, c),
        S_PRESETS => draw_presets(cx, c),
        S_MATRIX | S_MTX2 => draw_matrix(cx, c, sc),
        S_OUT => draw_out(cx, c),
        _ => draw_sliders(cx, c, sc),
    }
}

fn vis_in<'a>(cx: &'a Cx) -> VisIn<'a> {
    VisIn { sh: cx.sh, resp: &cx.w.resp, secs: cx.secs }
}

/// The value, the two lines of the name and the lit mark under a slab at column centre `x`.
fn under_slab(cx: &Cx, c: &mut Canvas, p: usize, x: i32, big: bool, y_value: i32, y_name: i32, y_under: i32, half: i32) {
    let pal = &cx.p;
    let lit = cx.w.lit == p;
    let txt_v = show(p, cx.sh.n(p));
    if big {
        bold(c, &txt_v, x, y_value, Face::C24, pal.ink, lit);
    } else {
        bold(c, &txt_v, x, y_value, if lit { Face::S14 } else { Face::M14 }, pal.ink, false);
    }
    let name = name_of(p);
    let mut parts = name.splitn(2, ' ');
    let (a, b) = (parts.next().unwrap_or(""), parts.next());
    ctext(c, a, x, y_name, Face::C14, pal.dim, 1.0);
    if let Some(b) = b {
        ctext(c, b, x, y_name + 15, Face::C14, pal.dim, 1.0);
    }
    if lit {
        c.rect(x - half - 4, y_under, half * 2 + 8, 4, pal.ink);
    } else {
        c.rect(x - half - 4, y_under + 1, half * 2 + 8, 1, pal.hair);
    }
}

fn draw_sliders(cx: &Cx, c: &mut Canvas, sc: usize) {
    let pal = cx.p;
    let ps = lit_list(sc);
    let n = ps.len();
    ctext_left(c, SECTIONS[sc], 24, 84, Face::C24, pal.ink, 3.0);
    c.rect(24, 92, 50, 5, pal.acc);
    // the words under the title
    let (mut line, mut y) = (String::new(), 118);
    for w in describe(sc).split_whitespace() {
        let next = if line.is_empty() { w.to_string() } else { format!("{line} {w}") };
        if ui_kit::width(&next, Face::R14, 0.0) > 204 && !line.is_empty() {
            txt(c, &line, 24, y, Face::R14, pal.dim, -1, 0.0);
            y += 17;
            line = w.to_string();
        } else {
            line = next;
        }
    }
    txt(c, &line, 24, y, Face::R14, pal.dim, -1, 0.0);
    vis(c, pal, sc, 24, 166, 208, 136, &vis_in(cx));
    let (pw, big) = (col_pw(n), n <= 9);
    for (i, p) in ps.into_iter().enumerate() {
        let x = col_x(i, n);
        let pick = is_pick(p);
        let v = cx.sh.n(p);
        let bip = matches!(defs()[p].kind, Kind::Bi | Kind::Semi(_));
        slab(c, &pal, x - pw / 2.0, SLAB_Y, pw, SLAB_H, v, if pick { pal.amber } else { pal.acc }, bip);
        under_slab(cx, c, p, x.round() as i32, big, VALUE_Y, NAME_Y, UNDER_Y, (pw / 2.0) as i32);
    }
}

fn ctext_left(c: &mut Canvas, s: &str, x: i32, y: i32, face: Face, col: u32, track: f32) {
    txt(c, s, x, y, face, col, -1, track);
}

fn draw_out(cx: &Cx, c: &mut Canvas) {
    let pal = cx.p;
    txt(c, "OUTPUT", 24, 72, Face::R14, pal.dim, -1, 2.0);
    for (k, p) in lit_list(S_OUT).into_iter().enumerate() {
        let x = out_x(k);
        slab(c, &pal, x - 18.0, 84.0, 36.0, 94.0, cx.sh.n(p), if is_pick(p) { pal.amber } else { pal.acc }, false);
        under_slab(cx, c, p, x as i32, false, 206, 224, 246, 18);
    }
    vis(c, pal, S_OUT, 24, 262, 356, 80, &vis_in(cx));
    txt(c, "CHAIN · TAP A BLOCK TO MUTE IT", 400, 72, Face::R14, pal.dim, -1, 1.0);
    for (k, (name, _)) in CHAIN.iter().enumerate() {
        let on = chain_active(cx.sh, k);
        let r = chain_rect(k);
        c.rect(r.x, r.y, r.w, r.h, if on { pal.ink } else { pal.paper });
        outline(c, r, 2, pal.ink);
        txt(c, name, r.x + 12, r.y + 21, Face::S14, if on { pal.paper } else { pal.dim }, -1, 1.0);
        txt(c, if on { "ON" } else { "OFF" }, r.x + r.w - 12, r.y + 21, Face::M14, if on { pal.paper } else { pal.dim }, 1, 1.0);
    }
}

fn draw_matrix(cx: &Cx, c: &mut Canvas, sc: usize) {
    let pal = cx.p;
    let off = if sc == S_MATRIX { 0 } else { 6 };
    txt(c, &format!("SLOTS {} TO {} · TAP A CHOICE: LEFT HALF BACK, RIGHT HALF NEXT · DRAG THE BAR", off + 1, off + 6), 24, 72, Face::R14, pal.dim, -1, 0.0);
    for r in 0..6 {
        let s = off + r;
        let y = slot_y(r);
        let (src, dst, amt) = (cx.sh.pick(mx(s, 0)), cx.sh.pick(mx(s, 1)), cx.sh.n(mx(s, 2)));
        let lit = cx.w.lit == mx(s, 2);
        txt(c, &format!("{}", s + 1), 24, y + 26, Face::S14, pal.dim, -1, 0.0);
        for (x0, name, set) in [(56, MOD_SRC[src.min(N_SRC - 1)], src > 0), (292, MOD_DST[dst.min(N_DST - 1)], dst > 0)] {
            let rc = Rect::new(x0, y, 200, MX_ROW_H);
            c.rect(rc.x, rc.y, rc.w, rc.h, pal.paper2);
            outline(c, rc, 2, pal.ink);
            ctext(c, name, x0 + 100, y + 25, Face::S14, if set { pal.ink } else { pal.dim }, 1.0);
            tri(c, (x0 + 14) as f32, (y + 19) as f32, 6.0, false, pal.dim);
            tri(c, (x0 + 186) as f32, (y + 19) as f32, 6.0, true, pal.dim);
        }
        tri(c, 274.0, (y + 19) as f32, 8.0, true, pal.acc);
        let (ax, aw) = (516.0, 216.0);
        let (mid, vx) = (ax + aw / 2.0, ax + aw * amt);
        let live = src > 0 && dst > 0;
        frect(c, ax, (y + 15) as f32, aw, 8.0, pal.paper2);
        outline(c, Rect::new(ax as i32, y + 15, aw as i32, 8), 1, pal.hair);
        frect(c, mid.min(vx), (y + 15) as f32, (vx - mid).abs(), 8.0, if live { pal.acc } else { pal.hair });
        frect(c, mid - 1.0, (y + 7) as f32, 2.0, 24.0, pal.dim);
        frect(c, vx - 3.0, (y + 7) as f32, 6.0, 24.0, pal.ink);
        let a = ((amt - 0.5) * 198.0).round() as i32;
        bold(c, &format!("{}{}", if a >= 0 { "+" } else { "" }, a), 800 - 24 - ui_kit::width("+99", Face::S14, 0.0) / 2 - 2, y + 25, Face::S14, pal.ink, lit);
    }
}

fn draw_presets(cx: &Cx, c: &mut Canvas) {
    let pal = cx.p;
    let br = cx.br;
    txt(c, "CATEGORY", 24, 72, Face::R14, pal.dim, -1, 2.0);
    for k in 0..br.n_chips().min(12) {
        let r = cat_rect(k);
        let on = br.cat == k;
        c.rect(r.x, r.y, r.w, r.h, if on { pal.ink } else { pal.paper });
        outline(c, r, 2, pal.ink);
        let name = if k == 1 { "FAVS".to_string() } else { br.chip_label(k).to_uppercase() };
        ctext(c, &fit(&name, Face::S14, 0.5, r.w - 6), r.x + r.w / 2, r.y + 20, Face::S14, if on { pal.paper } else { pal.ink }, 0.5);
    }
    button(c, &pal, SAVE_RECT, "SAVE / USER", false, 2);
    let len = cx.blist.len();
    let pages = len.div_ceil(PRESETS_PER_PAGE).max(1);
    let start = cx.bscroll.min(len.saturating_sub(1)) / PRESETS_PER_PAGE * PRESETS_PER_PAGE;
    txt(c, &format!("{} PRESETS · PAGE {}/{}", len, page_of(start) + 1, pages), 204, 72, Face::R14, pal.dim, -1, 2.0);
    if len == 0 {
        txt(c, "NO PRESETS HERE YET", 204, 120, Face::M14, pal.dim, -1, 1.0);
    }
    for k in 0..PRESETS_PER_PAGE {
        let Some(&idx) = cx.blist.get(start + k) else { break };
        let r = preset_rect(k);
        let on = cx.br.anchor() == Some(idx);
        c.rect(r.x, r.y, r.w, r.h, if on { pal.acc } else { pal.paper2 });
        if !on {
            outline(c, r, 1, pal.hair);
        }
        let (fg, sub) = if on { (pal.on, pal.on) } else { (pal.ink, pal.dim) };
        txt(c, &fit(br.preset_name(idx), Face::S14, 0.0, r.w - 30), r.x + 8, r.y + 22, Face::S14, fg, -1, 0.0);
        let mut cat = br.preset_category(idx).to_uppercase();
        if on && br.edited() {
            cat.push_str(" *");
        }
        txt(c, &cat, r.x + 8, r.y + 41, Face::C14, sub, -1, 1.0);
        if br.is_fav(idx) {
            star(c, (r.x + r.w - 14) as f32, (r.y + 14) as f32, 7.0, true, if on { pal.on } else { pal.amber });
        }
    }
    let labels = ["PG UP", "PG DN", "RANDOM", "INIT", "FAV", if br.audition() { "AUDITION ON" } else { "AUDITION" }];
    for (k, l) in labels.iter().enumerate() {
        let on = (k == 5 && br.audition()) || (k == 4 && br.current_is_fav());
        let r = pbtn_rect(k);
        if k == 4 {
            c.rect(r.x, r.y, r.w, r.h, if on { pal.ink } else { pal.paper });
            outline(c, r, 2, pal.ink);
            star(c, (r.x + 22) as f32, (r.y + r.h / 2) as f32, 8.0, on, if on { pal.paper } else { pal.ink });
            txt(c, l, r.x + 36, r.y + r.h / 2 + 5, Face::S14, if on { pal.paper } else { pal.ink }, -1, 1.0);
        } else {
            button(c, &pal, r, l, on, 2);
        }
    }
}

/// The 32 bands of the monolith: the analyser's 64 log bands taken two by two.
pub fn bands32(v: &Viz) -> [f32; 32] {
    std::array::from_fn(|i| ((v.level[i * 2] + v.level[i * 2 + 1]) * 0.5).clamp(0.0, 1.0))
}

fn draw_home(cx: &Cx, c: &mut Canvas) {
    let pal = cx.p;
    let sp = bands32(cx.viz);
    // two constructivist wedges, the ring behind the monolith
    fill_poly(c, &[(24.0, 254.0), (24.0, 66.0), (300.0, 254.0)], pal.acc, 0.16);
    fill_poly(c, &[(776.0, 254.0), (776.0, 66.0), (500.0, 254.0)], pal.acc, 0.16);
    let (ccx, ccy) = (400.0, 158.0);
    c.ring(ccx, ccy, 98.0, 3.0, pal.hair);
    let ring2: Vec<(f32, f32)> = (0..64).map(|k| (ccx + (k as f32 / 64.0 * TAU).cos() * 80.0, ccy + (k as f32 / 64.0 * TAU).sin() * 80.0)).collect();
    for i in 0..ring2.len() {
        let (a, b) = (ring2[i], ring2[(i + 1) % ring2.len()]);
        line_a(c, a.0, a.1, b.0, b.1, 1.5, pal.acc, 0.6);
    }
    let t = cx.secs * 1000.0;
    match cx.w.view {
        0 => {
            let (x, y, w, h, cut) = (330.0, 66.0, 140.0, 184.0, 24.0);
            fill_poly(c, &[(x, y + h), (x, y + cut), (x + cut, y), (x + w - cut, y), (x + w, y + cut), (x + w, y + h)], pal.mono, 1.0);
            for (i, s) in sp.iter().enumerate() {
                let ly = y + h - 6.0 - i as f32 * (h - 12.0) / 31.0;
                let len = 8.0 + s * (w * 0.5 + 150.0);
                let cxm = x + w / 2.0;
                line_a(c, cxm - len, ly, cxm + len, ly, if i % 4 == 0 { 2.2 } else { 1.3 }, pal.line, 0.45 + s * 0.55);
            }
            c.rect((x - 30.0) as i32, (y + h) as i32, (w + 60.0) as i32, 4, pal.ink);
        }
        1 => {
            // the real output, one cycle locked to a rising zero crossing
            let mut buf = vec![0.0f32; 1024];
            cx.sh.scope_mono(&mut buf);
            let peak = buf.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let start = (0..512).find(|i| buf[*i] <= 0.0 && buf[i + 1] > 0.0).unwrap_or(0);
            let gain = 90.0 / peak.max(0.12);
            let pts: Vec<(f32, f32)> = (0..=160).map(|k| (24.0 + k as f32 * 4.7, 158.0 - buf[start + k * 3].clamp(-1.5, 1.5) * gain)).collect();
            polyline(c, &[(24.0, 158.0), (776.0, 158.0)], 1.0, pal.hair, 1.0);
            polyline(c, &pts, 3.0, pal.acc, 1.0);
        }
        2 => {
            let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
            cx.sh.scope_stereo(&mut l, &mut r);
            let peak = l.iter().chain(r.iter()).fold(0.0f32, |m, v| m.max(v.abs()));
            let gain = 85.0 / peak.max(0.12);
            let pts: Vec<(f32, f32)> = (0..512).step_by(2).map(|k| (400.0 + l[k] * gain * 1.2, 158.0 - r[k] * gain)).collect();
            polyline(c, &pts, 2.0, pal.acc, 1.0);
        }
        3 => {
            let pts: Vec<(f32, f32)> = (0..=160)
                .map(|k| {
                    let a = k as f32 / 160.0 * PI * 8.0 + t * 0.0015;
                    let r = 16.0 + k as f32 * 0.6 + sp[(k / 5) % 32] * 40.0;
                    (400.0 + a.cos() * r, 158.0 + a.sin() * r * 0.8)
                })
                .collect();
            polyline(c, &pts, 2.5, pal.acc, 1.0);
        }
        _ => {
            for i in 0..64usize {
                let a = i as f32 * 2.399 + t * 0.0006 * (1.0 + (i % 3) as f32);
                let r = 24.0 + ((i * 37) % 130) as f32 + sp[i % 32] * 36.0;
                c.circle(400.0 + a.cos() * r * 1.4, 158.0 + a.sin() * r * 0.62, 2.0 + sp[i % 32] * 6.0, if i % 5 == 0 { pal.amber } else { pal.acc });
            }
        }
    }
    txt(c, &format!("{} · TAP: NEXT VIEW · DRAG ACROSS TO PLAY", VIEWS[cx.w.view % 5]), 24, 76, Face::R14, pal.dim, -1, 2.0);
    c.rect(24, 254, 752, 3, pal.ink);
    for (i, p) in MACROS.iter().enumerate() {
        let (mxp, lit) = (24 + i as i32 * 152, cx.w.lit == ix(*p));
        let v = cx.sh.n(ix(*p));
        txt(c, MACRO_NAMES[i], mxp, 280, Face::R14, pal.dim, -1, 2.0);
        let s = show(ix(*p), v);
        txt(c, &s, mxp, 312, Face::C24, pal.ink, -1, 0.0);
        if lit {
            txt(c, &s, mxp + 1, 312, Face::C24, pal.ink, -1, 0.0);
        }
        c.rect(mxp, 324, 136, 2, pal.hair);
        frect(c, mxp as f32, 321.0, 136.0 * v, 8.0, if i % 2 == 1 { pal.amber } else { pal.acc });
    }
}

// ------------------------------------------------------------------------------------------------ header and bar

fn draw_header(cx: &Cx, c: &mut Canvas) {
    let pal = cx.p;
    c.rect(0, 0, W, HEADER_H, pal.paper);
    c.rect(0, HEADER_H - 2, W, 2, pal.ink);
    let (br, sh) = (cx.br, cx.sh);
    let pr = (1.0 - cx.w.scroll / 300.0).clamp(0.0, 1.0);
    txt(c, "DREAD", 24, 17, Face::R14, pal.dim, -1, 4.0);
    fill_poly(c, &[(104.0, 9.0), (110.0, 3.0), (116.0, 9.0), (116.0, 17.0), (104.0, 17.0)], pal.acc, 1.0);
    let anchor = br.anchor();
    let meta = if !cx.status.is_empty() {
        cx.status.to_uppercase()
    } else {
        match anchor {
            Some(i) => format!("{} · {}/{}", br.preset_category(i).to_uppercase(), i + 1, br.count()),
            None => "INIT".to_string(),
        }
    };
    txt(c, &fit(&meta, Face::R14, 1.0, 170), 126, 17, Face::R14, if cx.status.is_empty() { pal.dim } else { pal.amber }, -1, 1.0);
    let name = if br.edited() { br.name() } else { br.name() };
    let nx = if br.edited() { 40 } else { 24 };
    if br.edited() {
        c.circle(30.0, 38.0, 4.0, pal.amber);
    }
    txt(c, &fit(&name, Face::C24, 0.0, 300 - nx), nx, 46, Face::C24, pal.ink, -1, 0.0);
    let sp = bands32(cx.viz);
    if pr > 0.02 {
        let a = pr;
        // the preset keys fade out as the view leaves HOME
        let ink = mix(pal.paper, pal.ink, a);
        for (r, right) in [(PREV_RECT, false), (NEXT_RECT, true)] {
            c.rect(r.x, r.y, r.w, r.h, mix(pal.paper, pal.paper, a));
            outline(c, r, 2, ink);
            tri(c, (r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32, 7.0, right, ink);
        }
        let fav = br.current_is_fav();
        c.rect(FAV_RECT.x, FAV_RECT.y, FAV_RECT.w, FAV_RECT.h, if fav { ink } else { pal.paper });
        outline(c, FAV_RECT, 2, ink);
        star(c, (FAV_RECT.x + FAV_RECT.w / 2) as f32, (FAV_RECT.y + FAV_RECT.h / 2) as f32, 9.0, fav, if fav { pal.paper } else { ink });
        let mode = format!("MODE {} · A {} · B {}", MODES[sh.pick(ix(P::Mode)).min(5)], 1 + sh.pick(ix(P::AVoices)), 1 + sh.pick(ix(P::BVoices)));
        txt(c, &mode, 340, 54, Face::R14, mix(pal.paper, pal.dim, a), -1, 1.0);
    }
    if pr < 0.98 {
        let a = 1.0 - pr;
        for (k, s) in sp.iter().enumerate() {
            let h = 2.0 + s * 38.0;
            frect(c, 340.0 + k as f32 * 7.5, 49.0 - h, 5.0, h, mix(pal.paper, pal.acc, a));
        }
        c.rect(340, 49, 240, 2, mix(pal.paper, pal.ink, a));
    }
    // the theme key: a disc, half filled
    let (tx, ty) = (THEME_RECT.x as f32 + 24.0, THEME_RECT.y as f32 + 24.0);
    c.ring(tx, ty, 11.0, 2.5, pal.ink);
    let half: Vec<(f32, f32)> = (0..=24).map(|k| (tx + (-PI / 2.0 + k as f32 / 24.0 * PI).cos() * 11.0, ty + (-PI / 2.0 + k as f32 / 24.0 * PI).sin() * 11.0)).collect();
    fill_poly(c, &half, pal.ink, 1.0);
    // the level: eight bars of the real analyser
    for m in 0..8usize {
        let v = (0..8).map(|j| cx.viz.level[m * 8 + j]).sum::<f32>() / 8.0;
        let h = 2.0 + v * 30.0;
        frect(c, 656.0 + m as f32 * 15.0, 40.0 - h, 11.0, h, pal.acc);
    }
    ctext(c, &format!("LEVEL {}", (sh.n(ix(P::Level)) * 99.0).round() as i32), 716, 53, Face::R14, pal.dim, 1.0);
}

fn draw_bar(cx: &Cx, c: &mut Canvas) {
    let pal = cx.p;
    c.rect(0, BAR_RULE, W, H - BAR_RULE, pal.paper);
    c.rect(0, BAR_RULE, W, 2, pal.ink);
    let p = cx.w.lit;
    let txt_v = show(p, cx.sh.n(p));
    txt(c, &format!("PLATTER · {} {}", name_of(p), txt_v), 24, READOUT_Y, Face::R14, pal.dim, -1, 2.0);
    for i in 0..N {
        c.rect(4 + i as i32 * SW as i32, SEG_Y, SW as i32 - 5, SEG_H, pal.paper2);
    }
    let tx = 3.0 + (cx.w.scroll / MAX_SCROLL) * (794.0 - SW);
    c.rect(tx.round() as i32, SEG_Y - 2, SW as i32, SEG_H + 4, pal.ink);
    for (i, name) in SECTIONS.iter().enumerate() {
        let near = (cx.w.scroll - i as f32 * W as f32).abs() < W as f32 / 2.0;
        let x = 4 + i as i32 * SW as i32 + (SW as i32 - 5) / 2;
        ctext(c, name, x, 424, if near { Face::S14 } else { Face::C14 }, if near { pal.ink } else { pal.dim }, 0.0);
    }
}

/// The whole window: the screens at the view, the header over them, the bar under them.
pub fn draw_all(cx: &Cx) -> Vec<u8> {
    let mut out = Canvas::new(W as usize, H as usize);
    out.fill(cx.p.paper);
    let sc = cx.w.scroll.clamp(0.0, MAX_SCROLL);
    let a = (sc / W as f32).floor() as usize;
    let off = (sc - a as f32 * W as f32).round() as i32;
    for (k, s) in [a, a + 1].into_iter().enumerate() {
        if s >= N || (k == 1 && off == 0) {
            continue;
        }
        let mut page = Canvas::new(W as usize, H as usize);
        draw_screen(cx, s, &mut page);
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
    draw_header(cx, &mut out);
    draw_bar(cx, &mut out);
    out.px
}
