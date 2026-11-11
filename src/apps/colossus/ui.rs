//! COLOSSUS's self-drawn 800x480 picture and its touch zones. Four views: PLAY (two mirrored layer sections with the
//! voice keys, a filter and envelope window and a bank of faders, the layer balance in the middle), LAYER I and LAYER II
//! (four pages each: OSC, FILTER, ENV, TOUCH with a large live picture over every control) and GLOBAL (ensemble,
//! split, ribbon and performance controls). The ribbon runs along the foot of every view.
//!
//! The static art of each view (plates, slots, engraving) is drawn once and cached with the touch zones and the list of
//! moving parts; every frame copies the cache and draws only what moves (fader caps, values, lamps, meters, the live
//! filter and envelope pictures, the ribbon cursor). What is drawn and what answers a touch come from one pass, so they
//! cannot drift apart.

use super::dsp::{Env, EnvP};
use super::engine::Shared;
use super::params::*;
use super::skin::*;
use crate::apps::pedalboard::canvas::*;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::Ordering::Relaxed;

pub const PW: usize = 800;
pub const PH: usize = 480;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Play,
    Layer(usize),
    Global,
}

impl View {
    pub const ALL: [View; 4] = [View::Play, View::Layer(0), View::Layer(1), View::Global];
    pub fn name(self) -> &'static str {
        match self {
            View::Play => "PLAY",
            View::Layer(0) => "LAYER I",
            View::Layer(_) => "LAYER II",
            View::Global => "GLOBAL",
        }
    }
    pub fn next(self) -> View {
        let i = View::ALL.iter().position(|v| *v == self).unwrap_or(0);
        View::ALL[(i + 1) % 4]
    }
}

pub const PAGES: [&str; 4] = ["OSC", "FILTER", "ENV", "TOUCH"];
pub const VOICE_NAMES: [&str; 8] = ["BRASS", "STRINGS", "PIANO", "ORGAN", "BASS", "CLAV", "CHOIR", "SWEEP"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    /// a vertical fader for a parameter
    Fader(usize),
    /// a horizontal fader
    HFader(usize),
    /// a button that sets a stepped parameter to one position
    Choice(usize, usize),
    /// a button that steps a stepped parameter on
    Cycle(usize),
    Knob(usize),
    Tab(View),
    Sub(usize),
    /// layer, voice key
    Voice(usize, usize),
    Ribbon,
    Bend,
    Presets,
}

#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hit: Hit,
    /// the travel of a fader: its two ends along the axis
    pub a: i32,
    pub b: i32,
}

impl Zone {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x as f32 && y >= self.y as f32 && x < (self.x + self.w) as f32 && y < (self.y + self.h) as f32
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Lit {
    Never,
    Choice(usize, usize),
    Cycle(usize),
    Voice(usize, usize),
    Tab(View),
    Sub(usize),
}

#[derive(Clone, Copy, Debug)]
enum Hero {
    Filter,
    Env,
    Osc,
    Touch,
    Ensemble,
    Split,
    PlayWindow,
}

#[derive(Clone, Debug)]
enum Item {
    Fader { p: usize, x: i32, y0: i32, y1: i32, w: i32 },
    HFader { p: usize, x0: i32, x1: i32, y: i32 },
    Knob { p: usize, cx: f32, cy: f32, r: f32 },
    Button { lit: Lit, x: i32, y: i32, w: i32, h: i32, label: String, f: Fnt },
    Readout { p: usize, x: i32, y: i32, w: i32, h: i32 },
    Hero { kind: Hero, layer: usize, x: i32, y: i32, w: i32, h: i32 },
    Meters { x: i32, y: i32, w: i32 },
    Notes { x: i32, y: i32, w: i32, h: i32 },
    Voices { x: i32, y: i32, w: i32, h: i32 },
    Ribbon { x: i32, y: i32, w: i32, h: i32 },
    Bend { x0: i32, x1: i32, y: i32 },
}

struct Cache {
    key: (View, usize),
    px: Vec<u8>,
    zones: Vec<Zone>,
    items: Vec<Item>,
}

/// What the picture needs from the app each frame.
pub struct Frame<'a> {
    pub sh: &'a Shared,
    /// controls the hero knobs sit on: (parameter, badge 1 or 2)
    pub focus: &'a [(usize, u8)],
    /// the last voice key pressed on each layer: (key, variant)
    pub voice: [Option<(usize, usize)>; 2],
    pub secs: f32,
    pub status: &'a str,
}

pub struct Ui {
    pub view: View,
    pub page: usize,
    cache: Option<Cache>,
    hold: [f32; 2],
    level: [f32; 2],
}

// ---------------------------------------------------------------- small helpers

/// The value as a few characters for the space over a fader.
pub fn short(i: usize, n: f32) -> String {
    let r = real(i, n);
    match defs()[i].kind {
        PKind::Amt => format!("{:.0}", r * 100.0),
        PKind::Bi => format!("{:+.0}", r * 100.0),
        PKind::Pick(l) => l[pick_of(l.len(), n)].to_string(),
        PKind::Exp(_, _, "Hz") => {
            if r >= 1000.0 {
                format!("{:.1}k", r / 1000.0)
            } else {
                format!("{r:.0}")
            }
        }
        PKind::Exp(_, _, _) => format!("{r:.2}"),
        PKind::Lin(_, _, "ct") => format!("{r:+.0}"),
        PKind::Lin(_, _, _) => format!("{r:.1}"),
        PKind::Time(..) | PKind::Hold(..) => {
            if r.is_infinite() {
                "HOLD".into()
            } else if r < 1.0 {
                format!("{:.0}m", r * 1000.0)
            } else {
                format!("{r:.1}s")
            }
        }
        PKind::Note(..) => note_name(r as u8),
    }
}

fn plate_tones(layer: usize) -> (u32, u32) {
    if layer == 0 { (BRASS_HI, BRASS) } else { (SILVER_HI, SILVER) }
}

fn lip(layer: usize) -> u32 {
    if layer == 0 { mix(BRASS_HI, WHITE, 0.4) } else { mix(SILVER_HI, WHITE, 0.4) }
}

struct B<'a> {
    c: &'a mut Canvas,
    zones: Vec<Zone>,
    items: Vec<Item>,
}

impl B<'_> {
    fn zone(&mut self, x: i32, y: i32, w: i32, h: i32, hit: Hit, a: i32, b: i32) {
        self.zones.push(Zone { x, y, w, h, hit, a, b });
    }

    /// A vertical fader whose travel runs from `y1` (bottom, 0) up to `y0` (top, 1). The label is engraved under it.
    fn fader(&mut self, p: usize, x: i32, y0: i32, y1: i32, w: i32, label: &str, layer: usize) {
        let cx = x + w / 2;
        // the slot, tick marks either side
        for i in 0..=10 {
            let y = y1 - (y1 - y0) * i / 10;
            let len = if i % 5 == 0 { 7 } else { 4 };
            self.c.rect_a(cx - 5 - len, y, len, 1, CUT, 0.75);
            self.c.rect_a(cx + 5, y, len, 1, CUT, 0.75);
        }
        self.c.rrect(cx - 3, y0 - 4, 7, y1 - y0 + 9, 3.0, 0x050403);
        self.c.rrect(cx - 2, y0 - 3, 5, y1 - y0 + 7, 2.0, 0x0F0C08);
        self.c.rect_a(cx - 3, y1 + 5, 7, 1, WHITE, 0.25);
        engrave(self.c, label, cx, y1 + 11, Fnt::S, CUT, lip(layer), 0);
        self.zone(x, y0 - 24, w, y1 - y0 + 52, Hit::Fader(p), y0, y1);
        self.items.push(Item::Fader { p, x, y0, y1, w });
    }

    fn hfader(&mut self, p: usize, x0: i32, x1: i32, y: i32, label: &str, layer: usize) {
        for i in 0..=10 {
            let x = x0 + (x1 - x0) * i / 10;
            let len = if i % 5 == 0 { 6 } else { 3 };
            self.c.rect_a(x, y - 5 - len, 1, len, CUT, 0.75);
            self.c.rect_a(x, y + 5, 1, len, CUT, 0.75);
        }
        self.c.rrect(x0 - 4, y - 3, x1 - x0 + 9, 7, 3.0, 0x050403);
        self.c.rrect(x0 - 3, y - 2, x1 - x0 + 7, 5, 2.0, 0x0F0C08);
        engrave(self.c, label, (x0 + x1) / 2, y - 24, Fnt::S, CUT, lip(layer), 0);
        self.zone(x0 - 14, y - 22, x1 - x0 + 28, 44, Hit::HFader(p), x0, x1);
        self.items.push(Item::HFader { p, x0, x1, y });
    }

    fn knob(&mut self, p: usize, cx: i32, cy: i32, r: i32, label: &str) {
        engrave(self.c, label, cx, cy + r + 10, Fnt::S, INK, mix(INK, BLACK, 0.8), 0);
        self.zone(cx - 22, cy - r - 10, 44, 2 * r + 36, Hit::Knob(p), cy, cy);
        self.items.push(Item::Knob { p, cx: cx as f32, cy: cy as f32, r: r as f32 });
    }

    fn button(&mut self, hit: Hit, lit: Lit, x: i32, y: i32, w: i32, h: i32, label: &str, f: Fnt) {
        key(self.c, x, y, w, h, false, label, f);
        self.zone(x, y, w, h, hit, 0, 0);
        self.items.push(Item::Button { lit, x, y, w, h, label: label.to_string(), f });
    }

    fn glass(&mut self, kind: Hero, layer: usize, x: i32, y: i32, w: i32, h: i32) {
        recess(self.c, x, y, w, h, 4.0);
        self.items.push(Item::Hero { kind, layer, x, y, w, h });
    }
}

// ---------------------------------------------------------------- the static views

fn header(b: &mut B, view: View) {
    walnut(b.c, 0, 0, 14, PH as i32);
    walnut(b.c, 786, 0, 14, PH as i32);
    plate(b.c, 18, 4, 764, 40, 6.0, 0x3A3125, 0x241D14);
    // the wordmark: tracked capitals in brass with a dark lip
    text_t(b.c, "COLOSSUS", 33, 11, Fnt::L, 0x050403, -1, 4);
    text_t(b.c, "COLOSSUS", 32, 10, Fnt::L, BRASS_HI, -1, 4);
    let mut x = 214;
    for (i, v) in View::ALL.iter().enumerate() {
        let w = [72, 88, 96, 88][i];
        b.button(Hit::Tab(*v), Lit::Tab(*v), x, 6, w, 36, v.name(), Fnt::S);
        x += w + 6;
    }
    b.items.push(Item::Voices { x: 584, y: 8, w: 104, h: 32 });
    b.button(Hit::Presets, Lit::Never, 696, 6, 82, 36, "PRESETS", Fnt::S);
}

fn ribbon(b: &mut B) {
    plate(b.c, 18, 384, 764, 90, 8.0, 0x3A3125, 0x211A11);
    engrave(b.c, "RIBBON", 28, 392, Fnt::S, DIM, BLACK, -1);
    b.button(Hit::Cycle(G_RMODE), Lit::Cycle(G_RMODE), 26, 408, 118, 36, "", Fnt::S);
    b.items.push(Item::Readout { p: G_RSPAN, x: 26, y: 448, w: 118, h: 22 });
    // the strip: a dark slot with a copper-brass band, tick marks every semitone of the span
    recess(b.c, 154, 390, 620, 78, 6.0);
    b.c.gradient(160, 396, 608, 66, 3.0, mix(BRASS, WHITE, 0.2), mix(BRASS_LO, BLACK, 0.2));
    for y in 397..461 {
        let g = noise(y as u32 * 53 + 11);
        b.c.rect_a(160, y, 608, 1, if g > 0.0 { WHITE } else { BLACK }, g.abs() * 0.07);
    }
    for i in 0..=48 {
        let x = 160 + i * 608 / 48;
        let long = i % 12 == 0;
        b.c.rect_a(x, 396, 1, if long { 18 } else if i % 4 == 0 { 11 } else { 6 }, CUT, 0.8);
        b.c.rect_a(x, 462 - if long { 18 } else if i % 4 == 0 { 11 } else { 6 }, 1, if long { 18 } else if i % 4 == 0 { 11 } else { 6 }, CUT, 0.8);
    }
    b.c.rect_a(160, 396, 608, 1, WHITE, 0.4);
    b.zone(150, 388, 628, 82, Hit::Ribbon, 160, 768);
    b.items.push(Item::Ribbon { x: 160, y: 396, w: 608, h: 66 });
}

fn layer_title(b: &mut B, q: usize, sx: i32, sy: i32) {
    let (hi, _) = plate_tones(q);
    let _ = hi;
    b.c.circle(sx as f32 + 22.0, sy as f32 + 20.0, 16.5, 0x1A140C);
    b.c.circle(sx as f32 + 22.0, sy as f32 + 20.0, 15.0, if q == 0 { BRASS_LO } else { SILVER_LO });
    b.c.circle_a(sx as f32 + 20.0, sy as f32 + 17.0, 8.0, WHITE, 0.18);
    engrave(b.c, if q == 0 { "I" } else { "II" }, sx + 22, sy + 14, Fnt::M, WHITE, BLACK, 0);
    engrave(b.c, if q == 0 { "LAYER I" } else { "LAYER II" }, sx + 46, sy + 12, Fnt::M, CUT, lip(q), -1);
}

fn feet_buttons(b: &mut B, q: usize, x: i32, y: i32, w: i32, h: i32, gap: i32) {
    for (i, l) in FEET.iter().enumerate() {
        b.button(Hit::Choice(lp(q, L_FEET), i), Lit::Choice(lp(q, L_FEET), i), x + i as i32 * (w + gap), y, w, h, l, Fnt::S);
    }
}

fn play(b: &mut B) {
    for q in 0..2 {
        let sx = if q == 0 { 20 } else { 448 };
        let sy = 52;
        let (hi, lo) = plate_tones(q);
        plate(b.c, sx, sy, 332, 328, 8.0, hi, lo);
        layer_title(b, q, sx, sy);
        feet_buttons(b, q, sx + 332 - 4 * 41 - 2, sy + 2, 40, 36, 1);
        for v in 0..8 {
            let (col, row) = (v % 4, v / 4);
            b.button(Hit::Voice(q, v), Lit::Voice(q, v), sx + 2 + col as i32 * 82, sy + 44 + row as i32 * 38, 80, 36, VOICE_NAMES[v], Fnt::S);
        }
        b.glass(Hero::PlayWindow, q, sx + 2, sy + 122, 328, 66);
        let list = [
            (L_SAW, "SAW"),
            (L_PULSE, "PUL"),
            (L_RING, "RING"),
            (L_HPF, "HPF"),
            (L_LPF, "LPF"),
            (L_LRES, "RES"),
            (L_AA, "ATK"),
            (L_AS, "SUS"),
            (L_AR, "REL"),
        ];
        for (i, (off, name)) in list.iter().enumerate() {
            let x = sx + 1 + (i as i32 * 332) / 9;
            b.fader(lp(q, *off), x, sy + 218, sy + 306, 36, name, q);
        }
    }
    // the middle column
    b.items.push(Item::Meters { x: 362, y: 72, w: 76 });
    b.items.push(Item::Notes { x: 358, y: 92, w: 84, h: 22 });
    b.knob(lp(0, L_LEVEL), 378, 140, 16, "LVL I");
    b.knob(lp(1, L_LEVEL), 422, 140, 16, "LVL II");
    b.hfader_plain(G_MIX, 366, 434, 222, "I  MIX  II");
    b.knob(G_MASTER, 378, 272, 16, "MASTER");
    b.knob(G_CMIX, 422, 272, 16, "CHORUS");
    b.items.push(Item::Bend { x0: 366, x1: 434, y: 362 });
    engrave(b.c, "BEND", 400, 338, Fnt::S, INK, mix(INK, BLACK, 0.8), 0);
    for x in [366, 400, 434] {
        b.c.rect_a(x, 349, 1, 6, DIM, 0.8);
    }
    b.zone(356, 334, 88, 46, Hit::Bend, 366, 434);
}

fn layer_page(b: &mut B, q: usize, page: usize) {
    let (hi, lo) = plate_tones(q);
    // sub tabs
    for (i, name) in PAGES.iter().enumerate() {
        b.button(Hit::Sub(i), Lit::Sub(i), 20 + i as i32 * 104, 50, 98, 36, name, Fnt::S);
    }
    engrave(b.c, View::Layer(q).name(), 780, 60, Fnt::M, INK, mix(INK, BLACK, 0.8), 1);
    let kind = [Hero::Osc, Hero::Filter, Hero::Env, Hero::Touch][page];
    b.glass(kind, q, 20, 92, 760, 120);
    plate(b.c, 20, 218, 760, 162, 8.0, hi, lo);
    // groups of faders: (caption, [(offset, label)])
    let groups: Vec<(&str, Vec<(usize, &str)>)> = match page {
        0 => vec![
            ("OSCILLATOR", vec![(L_SAW, "SAW"), (L_PULSE, "PULSE"), (L_WIDTH, "WIDTH"), (L_PWM, "PWM"), (L_SUB, "SUB"), (L_NOISE, "NOISE"), (L_SINE, "SINE"), (L_FINE, "FINE")]),
            ("RING MOD", vec![(L_RING, "RING"), (L_RPITCH, "PITCH"), (L_RATK, "ATK"), (L_RDEC, "DECAY")]),
        ],
        1 => vec![("HIGH-PASS", vec![(L_HPF, "FREQ"), (L_HRES, "RES")]), ("LOW-PASS", vec![(L_LPF, "FREQ"), (L_LRES, "RES"), (L_KEY, "KEY")]), ("FILTER ENVELOPE", vec![(L_FIL, "INIT"), (L_FAL, "PEAK"), (L_FA, "ATK"), (L_FD, "DEC"), (L_FR, "REL")])],
        2 => vec![("FILTER ENVELOPE", vec![(L_FIL, "INIT"), (L_FAL, "PEAK"), (L_FA, "ATK"), (L_FD, "DEC"), (L_FR, "REL")]), ("AMPLIFIER ENVELOPE", vec![(L_AIL, "INIT"), (L_AAL, "PEAK"), (L_AA, "ATK"), (L_AD, "DEC"), (L_AS, "SUS"), (L_AR, "REL")])],
        _ => vec![("LFO", vec![(L_LRATE, "RATE"), (L_LDEL, "DELAY"), (L_LPIT, "PITCH"), (L_LFIL, "FILT")]), ("VELOCITY", vec![(L_VLEV, "LEVEL"), (L_VBRI, "BRIGHT")]), ("AFTERTOUCH", vec![(L_TLEV, "LEVEL"), (L_TBRI, "BRIGHT"), (L_TPIT, "PITCH")]), ("OUTPUT", vec![(L_PAN, "PAN"), (L_LEVEL, "LEVEL")])],
    };
    let mut x = 28;
    for (caption, list) in &groups {
        let gx = x;
        for (off, name) in list {
            b.fader(lp(q, *off), x, 262, 346, 44, name, q);
            x += 46;
        }
        engrave(b.c, caption, gx, 226, Fnt::S, CUT, lip(q), -1);
        b.c.rect_a(gx, 238, x - gx - 4, 1, CUT, 0.5);
        x += 14;
    }
    if page == 0 {
        engrave(b.c, "FEET", 640, 226, Fnt::S, CUT, lip(q), -1);
        b.c.rect_a(640, 238, 128, 1, CUT, 0.5);
        for i in 0..4 {
            let (col, row) = (i % 2, i / 2);
            b.button(Hit::Choice(lp(q, L_FEET), i), Lit::Choice(lp(q, L_FEET), i), 640 + col as i32 * 66, 248 + row as i32 * 42, 62, 38, FEET[i], Fnt::S);
        }
    }
}

fn global(b: &mut B) {
    b.glass(Hero::Ensemble, 0, 20, 52, 372, 140);
    b.glass(Hero::Split, 0, 400, 52, 380, 140);
    plate(b.c, 20, 198, 760, 182, 8.0, BRASS_HI, BRASS);
    let list = [
        (G_MASTER, "MASTER", "OUT"),
        (G_MIX, "MIX", "OUT"),
        (G_BRILL, "BRILL", "TONE"),
        (G_RES, "RES", "TONE"),
        (G_BEND, "BEND", "PLAY"),
        (G_RSPAN, "SPAN", "RIBBON"),
        (G_RGLIDE, "GLIDE", "RIBBON"),
        (G_CMIX, "MIX", "ENSEMBLE"),
        (G_CRATE, "RATE", "ENSEMBLE"),
        (G_CDEPTH, "DEPTH", "ENSEMBLE"),
        (G_DRIFT, "DRIFT", "ANALOG"),
        (G_SPLIT, "SPLIT", "SPLIT"),
    ];
    let mut x = 28;
    let mut last = "";
    let mut gx = x;
    for (p, name, group) in list {
        if group != last {
            if !last.is_empty() {
                engrave(b.c, last, gx, 206, Fnt::S, CUT, lip(0), -1);
                b.c.rect_a(gx, 218, x - gx - 4, 1, CUT, 0.5);
                x += 12;
            }
            last = group;
            gx = x;
        }
        b.fader(p, x, 252, 340, 40, name, 0);
        x += 42;
    }
    engrave(b.c, last, gx, 206, Fnt::S, CUT, lip(0), -1);
    b.c.rect_a(gx, 218, x - gx - 4, 1, CUT, 0.5);
    // the picks
    let px = 636;
    engrave(b.c, "LAYERS", px, 206, Fnt::S, CUT, lip(0), -1);
    for (i, l) in MODES.iter().enumerate() {
        b.button(Hit::Choice(G_MODE, i), Lit::Choice(G_MODE, i), px + i as i32 * 70, 220, 68, 36, l, Fnt::S);
    }
    engrave(b.c, "RIBBON", px, 262, Fnt::S, CUT, lip(0), -1);
    for (i, l) in RIBBON_MODES.iter().enumerate() {
        b.button(Hit::Choice(G_RMODE, i), Lit::Choice(G_RMODE, i), px + i as i32 * 48, 276, 46, 36, l, Fnt::S);
    }
    engrave(b.c, "OCTAVE", px, 318, Fnt::S, CUT, lip(0), -1);
    b.button(Hit::Cycle(G_OCT), Lit::Cycle(G_OCT), px, 332, 138, 36, "", Fnt::S);
}

impl B<'_> {
    /// A horizontal fader whose label is a legend on the chassis (the middle column).
    fn hfader_plain(&mut self, p: usize, x0: i32, x1: i32, y: i32, label: &str) {
        for i in 0..=10 {
            let x = x0 + (x1 - x0) * i / 10;
            let len = if i % 5 == 0 { 6 } else { 3 };
            self.c.rect_a(x, y - 5 - len, 1, len, DIM, 0.8);
            self.c.rect_a(x, y + 5, 1, len, DIM, 0.8);
        }
        self.c.rrect(x0 - 4, y - 3, x1 - x0 + 9, 7, 3.0, 0x050403);
        self.c.rrect(x0 - 3, y - 2, x1 - x0 + 7, 5, 2.0, 0x0F0C08);
        engrave(self.c, label, (x0 + x1) / 2, y - 26, Fnt::S, INK, mix(INK, BLACK, 0.8), 0);
        self.zone(x0 - 14, y - 22, x1 - x0 + 28, 44, Hit::HFader(p), x0, x1);
        self.items.push(Item::HFader { p, x0, x1, y });
    }
}

// ---------------------------------------------------------------- the moving parts

const ENV_SR: f32 = 500.0;
const GREEN_OCT: f32 = 6.0;

fn pick_idx(p: usize, n: f32) -> usize {
    match defs()[p].kind {
        PKind::Pick(l) => pick_of(l.len(), n),
        _ => 0,
    }
}

fn pick_text(p: usize, n: f32) -> &'static str {
    match defs()[p].kind {
        PKind::Pick(l) => l[pick_of(l.len(), n)],
        _ => "",
    }
}

fn held(sh: &Shared) -> Vec<(u8, f32, f32)> {
    let mut v = Vec::new();
    for n in 0..128usize {
        let k = sh.key_vel[n].load(Relaxed);
        if k > 0 {
            v.push((n as u8, k as f32 / 127.0, sh.key_press[n].load(Relaxed) as f32 / 255.0));
        }
    }
    v
}

/// The normalised position of a touch along a zone's travel (a fader, the ribbon, the bend strip), 0..1.
pub fn along(z: &Zone, x: f32, y: f32) -> f32 {
    let (a, b) = (z.a as f32, z.b as f32);
    let v = match z.hit {
        Hit::Fader(_) => y,
        _ => x,
    };
    if (b - a).abs() < 1.0 { 0.0 } else { ((v - a) / (b - a)).clamp(0.0, 1.0) }
}

fn resp_db(f: f32, hpf: f32, hres: f32, lpf: f32, lres: f32) -> f32 {
    let k = |r: f32| 1.6 - 1.54 * r.clamp(0.0, 1.0).powf(0.85);
    let mag = |w: f32, k: f32| 1.0 / (((1.0 - w * w).powi(2) + (k * w).powi(2)).sqrt().max(1e-4));
    let lp = mag(f / lpf, k(lres));
    let wh = f / hpf;
    let hp = wh * wh * mag(wh, k(hres));
    20.0 * (lp * hp).max(1e-6).log10()
}

fn poly(c: &mut Canvas, pts: &[(f32, f32)], t: f32, col: u32) {
    for w in pts.windows(2) {
        c.line(w[0].0, w[0].1, w[1].0, w[1].1, t, col);
    }
}

fn grid(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, nx: i32, ny: i32) {
    for i in 0..=nx {
        c.rect_a(x + w * i / nx, y, 1, h, WHITE, if i == 0 || i == nx { 0.10 } else { 0.05 });
    }
    for j in 0..=ny {
        c.rect_a(x, y + h * j / ny, w, 1, WHITE, if j == 0 || j == ny { 0.10 } else { 0.05 });
    }
}

/// The two-pole high-pass and low-pass in series as a response curve, with a ghost of where the filter envelope has
/// it right now.
fn filter_plot(c: &mut Canvas, q: usize, x: i32, y: i32, w: i32, h: i32, f: &Frame, labels: bool) {
    let sh = f.sh;
    let n = |o: usize| sh.n(lp(q, o));
    let r = |o: usize| real(lp(q, o), n(o));
    let brill = real(G_BRILL, sh.n(G_BRILL)) * 3.0;
    let res_add = real(G_RES, sh.n(G_RES)) * 0.6;
    let (hpf, hres, lpf, lres) = (r(L_HPF), n(L_HRES) + res_add * 0.5, r(L_LPF), n(L_LRES) + res_add);
    let (lo_db, hi_db) = (-54.0f32, 24.0f32);
    grid(c, x, y, w, h, 4, 5);
    let fx = |fr: f32| x as f32 + (fr / 20.0).ln() / (1000.0f32).ln() * w as f32;
    let yy = |db: f32| y as f32 + h as f32 - ((db - lo_db) / (hi_db - lo_db)).clamp(0.0, 1.0) * h as f32;
    let curve = |shift: f32| -> Vec<(f32, f32)> {
        let m = (1.0 * (shift * 0.6)).exp2();
        let sh2 = shift.exp2();
        (0..=w).step_by(2).map(|i| {
            let fr = 20.0 * 1000.0f32.powf(i as f32 / w as f32);
            (x as f32 + i as f32, yy(resp_db(fr, hpf * m, hres, lpf * sh2, lres)))
        }).collect()
    };
    let base = curve(brill);
    for p in &base {
        let top = p.1.round() as i32;
        c.rect_a(p.0 as i32, top, 2, y + h - top, AMBER, 0.13);
    }
    if sh.voices.load(Relaxed) > 0 {
        let live = curve(brill + sh.env_f[q].get() * GREEN_OCT);
        poly(c, &live, 1.2, mix(CAP, GLASS0, 0.25));
    }
    poly(c, &base, 2.0, AMBER);
    if labels {
        for (fr, s) in [(100.0, "100"), (1000.0, "1k"), (10000.0, "10k")] {
            let px = fx(fr) as i32;
            c.text(s, px, y + h - 14, Fnt::S, 1, DIM, 0);
        }
        c.text(&format!("LPF {}  RES {}   HPF {}  RES {}", short(lp(q, L_LPF), n(L_LPF)), short(lp(q, L_LRES), n(L_LRES)), short(lp(q, L_HPF), n(L_HPF)), short(lp(q, L_HRES), n(L_HRES))), x + 6, y + 4, Fnt::S, 1, AMBER, -1);
    }
}

/// An envelope on a logarithmic time axis (so a 5 ms attack and a 10 s release both read), the gate line, and a dot
/// riding the newest voice.
#[allow(clippy::too_many_arguments)]
fn env_plot(c: &mut Canvas, p: &EnvP, times: (f32, f32, f32), (lo, hi): (f32, f32), x: i32, y: i32, w: i32, h: i32, col: u32, live: Option<(f32, f32)>, f: &Frame) {
    let (a, d, r) = times;
    let t_gate = 1.2 * (a + d.min(8.0)) + 0.25;
    let total = t_gate + r * 1.2;
    let t0 = 0.02f32;
    let span = (1.0 + total / t0).ln();
    let warp = |t: f32| (1.0 + t / t0).ln() / span;
    let n = (total * ENV_SR) as usize + 2;
    let mut env = Env::default();
    let mut vals = Vec::with_capacity(n);
    env.gate_on(p);
    let gate_k = (t_gate * ENV_SR) as usize;
    for k in 0..n {
        if k == gate_k {
            env.gate_off();
        }
        vals.push(env.tick(p));
    }
    grid(c, x, y, w, h, 4, 4);
    let ymap = |v: f32| y as f32 + h as f32 - ((v - lo) / (hi - lo)).clamp(0.0, 1.0) * h as f32;
    let base = ymap(0.0f32.max(lo));
    let mut pts = Vec::with_capacity(w as usize);
    for i in 0..w {
        let u = i as f32 / (w - 1).max(1) as f32;
        let t = t0 * ((u * span).exp() - 1.0);
        let k = ((t * ENV_SR) as usize).min(n - 1);
        pts.push((x as f32 + i as f32, ymap(vals[k])));
    }
    for q in &pts {
        let (top, bot) = (q.1.min(base), q.1.max(base));
        c.rect_a(q.0 as i32, top as i32, 1, ((bot - top) as i32).max(1), col, 0.12);
    }
    let gx = x + (warp(t_gate) * (w - 1) as f32) as i32;
    for j in (0..h).step_by(4) {
        c.rect_a(gx, y + j, 1, 2, DIM, 0.55);
    }
    poly(c, &pts, 2.0, col);
    if let Some((t, v)) = live {
        let tt = if f.sh.gate.load(Relaxed) { t.min(t_gate) } else { t_gate + f.sh.rel.get() };
        let _ = tt;
        let px = x as f32 + warp(if f.sh.gate.load(Relaxed) { f.sh.age.get().min(t_gate) } else { t_gate + f.sh.rel.get() }) * (w - 1) as f32;
        c.circle_a(px, ymap(v), 7.0, WHITE, 0.15);
        c.circle(px, ymap(v), 3.5, WHITE);
    }
}

fn sim_label(q: usize, offs: &[(usize, &str)], f: &Frame) -> String {
    offs.iter().map(|(o, s)| format!("{s} {}", short(lp(q, *o), f.sh.n(lp(q, *o))))).collect::<Vec<_>>().join("  ")
}

fn env_hero(c: &mut Canvas, q: usize, x: i32, y: i32, w: i32, h: i32, f: &Frame) {
    let sh = f.sh;
    let r = |o: usize| real(lp(q, o), sh.n(lp(q, o)));
    let half = w / 2;
    let fp = EnvP::new(-r(L_FIL), r(L_FAL), 0.0, -r(L_FIL), r(L_FA), r(L_FD), r(L_FR), 1.0, ENV_SR);
    let ap = EnvP::new(r(L_AIL), r(L_AAL), r(L_AS), 0.0, r(L_AA), r(L_AD), r(L_AR), 1.0, ENV_SR);
    let live = sh.voices.load(Relaxed) > 0;
    c.text("FILTER ENVELOPE", x + 10, y + 6, Fnt::S, 1, AMBER, -1);
    c.text("AMPLIFIER ENVELOPE", x + half + 10, y + 6, Fnt::S, 1, AMBER, -1);
    env_plot(c, &fp, (r(L_FA), r(L_FD), r(L_FR)), (-1.0, 1.0), x + 10, y + 24, half - 24, h - 48, AMBER, live.then(|| (0.0, sh.env_f[q].get())), f);
    env_plot(c, &ap, (r(L_AA), r(L_AD), r(L_AR)), (0.0, 1.0), x + half + 10, y + 24, half - 24, h - 48, CAP, live.then(|| (0.0, sh.env_a[q].get())), f);
    c.text(&sim_label(q, &[(L_FIL, "I"), (L_FAL, "P"), (L_FA, "A"), (L_FD, "D"), (L_FR, "R")], f), x + 10, y + h - 18, Fnt::S, 1, DIM, -1);
    c.text(&sim_label(q, &[(L_AIL, "I"), (L_AAL, "P"), (L_AA, "A"), (L_AD, "D"), (L_AS, "S"), (L_AR, "R")], f), x + half + 10, y + h - 18, Fnt::S, 1, DIM, -1);
}

fn osc_hero(c: &mut Canvas, q: usize, x: i32, y: i32, w: i32, h: i32, f: &Frame) {
    let sh = f.sh;
    let n = |o: usize| sh.n(lp(q, o));
    let r = |o: usize| real(lp(q, o), n(o));
    let (saw, pul, sub, sine, noi) = (n(L_SAW), n(L_PULSE), n(L_SUB), n(L_SINE), n(L_NOISE));
    let width = r(L_WIDTH) / 100.0;
    let pw = (x + 10, y + 24, w * 5 / 8 - 20, h - 48);
    grid(c, pw.0, pw.1, pw.2, pw.3, 8, 4);
    let steps = pw.2 as usize;
    let mut wave = Vec::with_capacity(steps);
    for i in 0..steps {
        let t = i as f32 / steps as f32 * 2.0;
        let ph = t.fract();
        let mut v = (2.0 * ph - 1.0) * saw * 0.8 + if ph < width { 1.0 } else { -1.0 } * pul * 0.6 + if (t * 0.5).fract() < 0.5 { 1.0 } else { -1.0 } * sub * 0.5 + (TAU * t).sin() * sine * 0.8;
        v += noise(i as u32 * 7 + 3) * noi * 0.4;
        wave.push(v);
    }
    let peak = wave.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(0.45);
    let mid = pw.1 as f32 + pw.3 as f32 / 2.0;
    let pts: Vec<(f32, f32)> = wave.iter().enumerate().map(|(i, v)| (pw.0 as f32 + i as f32, mid - v / peak * pw.3 as f32 * 0.46)).collect();
    c.rect_a(pw.0, mid as i32, pw.2, 1, WHITE, 0.14);
    poly(c, &pts, 2.0, AMBER);
    c.text(&format!("OSCILLATOR   FEET {}   FINE {} ct", pick_text(lp(q, L_FEET), n(L_FEET)), short(lp(q, L_FINE), n(L_FINE))), x + 10, y + 6, Fnt::S, 1, AMBER, -1);
    c.text(&format!("SAW {}  PULSE {} @ {:.0}%  SUB {}  SINE {}  NOISE {}", short(lp(q, L_SAW), saw), short(lp(q, L_PULSE), pul), width * 100.0, short(lp(q, L_SUB), sub), short(lp(q, L_SINE), sine), short(lp(q, L_NOISE), noi)), x + 10, y + h - 18, Fnt::S, 1, DIM, -1);
    // the ring modulator's own envelope
    let rx = x + w * 5 / 8 + 10;
    let rw = w * 3 / 8 - 24;
    let (ra, rd, rr) = (r(L_RATK), r(L_RDEC), r(L_AR));
    let mut rp = EnvP::new(0.0, 1.0, 0.0, 0.0, ra, if rd.is_finite() { rd } else { 1.0 }, rr, 1.0, ENV_SR);
    if !rd.is_finite() {
        rp.hold = true;
        rp.sl = 1.0;
    }
    c.text(&format!("RING  {}  x{:.2}", short(lp(q, L_RING), n(L_RING)), r(L_RPITCH)), rx, y + 6, Fnt::S, 1, AMBER, -1);
    env_plot(c, &rp, (ra, if rd.is_finite() { rd } else { 1.0 }, rr), (0.0, 1.0), rx, y + 24, rw, h - 48, mix(CAP, GLASS0, 0.1), None, f);
    c.text(&format!("A {}  D {}", short(lp(q, L_RATK), n(L_RATK)), short(lp(q, L_RDEC), n(L_RDEC))), rx, y + h - 18, Fnt::S, 1, DIM, -1);
}

fn touch_hero(c: &mut Canvas, q: usize, x: i32, y: i32, w: i32, h: i32, f: &Frame) {
    let sh = f.sh;
    let n = |o: usize| sh.n(lp(q, o));
    let r = |o: usize| real(lp(q, o), n(o));
    let held = held(sh);
    let (vel, press) = held.iter().fold((0.0f32, 0.0f32), |(a, b), k| (a.max(k.1), b.max(k.2)));
    let pw = (w - 40) / 3;
    // LFO
    let lx = x + 10;
    let (rate, delay) = (r(L_LRATE), r(L_LDEL));
    c.text(&format!("LFO  {:.1} Hz  DELAY {}", rate, short(lp(q, L_LDEL), n(L_LDEL))), lx, y + 6, Fnt::S, 1, AMBER, -1);
    let (py, ph) = (y + 24, h - 48);
    grid(c, lx, py, pw, ph, 4, 4);
    let win = 4.0f32;
    let pts: Vec<(f32, f32)> = (0..pw).map(|i| {
        let t = i as f32 / pw as f32 * win;
        let g = if delay <= 0.001 { 1.0 } else { (t / delay).min(1.0) };
        (lx as f32 + i as f32, py as f32 + ph as f32 / 2.0 - (TAU * rate * t).sin() * g * ph as f32 * 0.42)
    }).collect();
    poly(c, &pts, 2.0, AMBER);
    let lfo = sh.lfo[q].get();
    c.circle(lx as f32 + pw as f32 - 4.0, py as f32 + ph as f32 / 2.0 - lfo * ph as f32 * 0.42, 3.5, WHITE);
    c.text(&format!("PITCH {}  FILTER {}", short(lp(q, L_LPIT), n(L_LPIT)), short(lp(q, L_LFIL), n(L_LFIL))), lx, y + h - 18, Fnt::S, 1, DIM, -1);
    // velocity
    let vx = x + 20 + pw;
    c.text("VELOCITY", vx, y + 6, Fnt::S, 1, AMBER, -1);
    grid(c, vx, py, pw, ph, 4, 4);
    let (vl, vb) = (n(L_VLEV), n(L_VBRI));
    let lev: Vec<(f32, f32)> = (0..=pw).step_by(3).map(|i| {
        let v = i as f32 / pw as f32;
        (vx as f32 + i as f32, py as f32 + ph as f32 - ((1.0 - vl) + vl * v) * ph as f32)
    }).collect();
    let bri: Vec<(f32, f32)> = (0..=pw).step_by(3).map(|i| {
        let v = i as f32 / pw as f32;
        (vx as f32 + i as f32, py as f32 + ph as f32 * 0.5 - (v - 0.6) * vb * 3.0 / 3.0 * ph as f32 * 0.5)
    }).collect();
    poly(c, &lev, 2.0, AMBER);
    poly(c, &bri, 1.6, CAP);
    if vel > 0.0 {
        let vxp = vx as f32 + vel * pw as f32;
        c.rect_a(vxp as i32, py, 1, ph, WHITE, 0.6);
    }
    c.text("LEVEL ", vx, y + h - 18, Fnt::S, 1, AMBER, -1);
    c.text("BRIGHT", vx + 48, y + h - 18, Fnt::S, 1, CAP, -1);
    // aftertouch
    let ax = x + 30 + 2 * pw;
    c.text("KEY PRESSURE", ax, y + 6, Fnt::S, 1, AMBER, -1);
    for (i, (name, off, scale, unit)) in [("LEVEL", L_TLEV, 70.0, "%"), ("BRIGHT", L_TBRI, 3.0, " oct"), ("PITCH", L_TPIT, 1.0, " st")].iter().enumerate() {
        let by = py + i as i32 * (ph / 3) + 2;
        let v = n(*off);
        c.text(name, ax, by, Fnt::S, 1, DIM, -1);
        let bx = ax + 52;
        let bw = pw - 52;
        recess(c, bx, by, bw, 12, 3.0);
        c.rect_a(bx + 2, by + 2, ((bw - 4) as f32 * v) as i32, 8, AMBER, 0.9);
        if press > 0.0 {
            let m = v * press;
            c.rect_a(bx + 2, by + 2, ((bw - 4) as f32 * m) as i32, 8, WHITE, 0.55);
        }
        c.text(&format!("+{:.1}{}", v * scale * if *off == L_TLEV { 1.0 } else { 1.0 }, unit), ax + pw - 2, by + 14, Fnt::S, 1, DIM, 1);
    }
    let _ = (delay, press);
}

fn ensemble_hero(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, f: &Frame) {
    let sh = f.sh;
    let (mixv, rate, depth) = (sh.n(G_CMIX), real(G_CRATE, sh.n(G_CRATE)), sh.n(G_CDEPTH));
    c.text(&format!("ENSEMBLE  MIX {}  RATE {:.1} Hz  DEPTH {}", short(G_CMIX, mixv), rate, short(G_CDEPTH, depth)), x + 10, y + 6, Fnt::S, 1, AMBER, -1);
    let (px, py, pw, ph) = (x + 10, y + 24, w - 20, h - 48);
    grid(c, px, py, pw, ph, 8, 4);
    for (k, col) in [(0.0f32, AMBER), (1.0, mix(AMBER, CAP, 0.5)), (2.0, CAP)] {
        let pts: Vec<(f32, f32)> = (0..pw).step_by(2).map(|i| {
            let t = i as f32 / pw as f32 * 2.0;
            (px as f32 + i as f32, py as f32 + ph as f32 / 2.0 - (TAU * (t + k / 3.0)).sin() * ph as f32 * (0.1 + 0.3 * depth))
        }).collect();
        poly(c, &pts, 1.6, mix(col, GLASS0, 0.1 + 0.5 * (1.0 - mixv)));
        let t = (f.secs * rate).fract() * 2.0;
        let ph_t = (t + k / 3.0).rem_euclid(2.0);
        let _ = ph_t;
    }
    let t = (f.secs * rate / 2.0).fract();
    let dx = px as f32 + t * pw as f32;
    c.rect_a(dx as i32, py, 1, ph, WHITE, 0.4);
    c.text("THREE TAPS, 0 / 120 / 240 DEG", x + 10, y + h - 18, Fnt::S, 1, DIM, -1);
}

fn split_hero(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, f: &Frame) {
    let sh = f.sh;
    let split_mode = pick_idx(G_MODE, sh.n(G_MODE)) == 1;
    let split = real(G_SPLIT, sh.n(G_SPLIT)) as i32;
    c.text(&format!("{}   SPLIT {}", if split_mode { "SPLIT" } else { "LAYERED" }, note_name(split as u8)), x + 10, y + 6, Fnt::S, 1, AMBER, -1);
    let (lo, hi) = (36i32, 96i32);
    let whites = (lo..=hi).filter(|n| ![1, 3, 6, 8, 10].contains(&(n % 12))).count() as f32;
    let (kx, ky, kw, kh) = (x + 10, y + 56, w - 20, h - 72);
    let wk = kw as f32 / whites;
    let held: Vec<u8> = held(sh).iter().map(|k| k.0).collect();
    let mut wi = 0.0f32;
    let mut pos = std::collections::HashMap::new();
    for n in lo..=hi {
        if ![1, 3, 6, 8, 10].contains(&(n % 12)) {
            pos.insert(n, wi);
            let on = held.contains(&(n as u8));
            let x0 = kx as f32 + wi * wk;
            c.rect_a(x0 as i32, ky, (wk - 1.0).max(1.0) as i32, kh, if on { AMBER } else { CAP }, if on { 1.0 } else { 0.85 });
            wi += 1.0;
        }
    }
    for n in lo..=hi {
        if [1, 3, 6, 8, 10].contains(&(n % 12)) {
            let on = held.contains(&(n as u8));
            let x0 = kx as f32 + wi_of(n, lo) * wk - wk * 0.3;
            c.rect_a(x0 as i32, ky, (wk * 0.6) as i32, kh * 6 / 10, if on { AMBER } else { 0x1A140C }, 1.0);
        }
    }
    let sx = kx as f32 + wi_of(split, lo) * wk;
    let (a, b) = (BRASS, SILVER);
    if split_mode {
        c.rect_a(kx, ky - 14, (sx - kx as f32) as i32, 6, a, 1.0);
        c.rect_a(sx as i32, ky - 14, kx + kw - sx as i32, 6, b, 1.0);
        c.rect_a(sx as i32, ky - 18, 2, kh + 18, WHITE, 0.9);
    } else {
        c.rect_a(kx, ky - 17, kw, 5, a, 1.0);
        c.rect_a(kx, ky - 10, kw, 5, b, 1.0);
    }
    c.text("I", kx + 4, ky - 30, Fnt::S, 1, a, -1);
    c.text("II", kx + kw - 4, ky - 30, Fnt::S, 1, b, 1);
}

/// White keys below `n` counted from `lo`: the x position of a note in key widths.
fn wi_of(n: i32, lo: i32) -> f32 {
    let whites = (lo..n).filter(|m| ![1, 3, 6, 8, 10].contains(&(m % 12))).count() as f32;
    if [1, 3, 6, 8, 10].contains(&(n % 12)) { whites } else { whites }
}

fn play_window(c: &mut Canvas, q: usize, x: i32, y: i32, w: i32, h: i32, f: &Frame) {
    let sh = f.sh;
    let r = |o: usize| real(lp(q, o), sh.n(lp(q, o)));
    filter_plot(c, q, x + 4, y + 4, 150, h - 8, f, false);
    let ap = EnvP::new(r(L_AIL), r(L_AAL), r(L_AS), 0.0, r(L_AA), r(L_AD), r(L_AR), 1.0, ENV_SR);
    let live = sh.voices.load(Relaxed) > 0;
    env_plot(c, &ap, (r(L_AA), r(L_AD), r(L_AR)), (0.0, 1.0), x + 164, y + 4, w - 168, h - 8, CAP, live.then(|| (0.0, sh.env_a[q].get())), f);
}

fn draw_item(c: &mut Canvas, it: &Item, f: &Frame, view: View, page: usize, lv: &[f32; 2], hold: &[f32; 2]) {
    let sh = f.sh;
    match it {
        Item::Fader { p, x, y0, y1, w } => {
            let n = sh.n(*p);
            let cx = x + w / 2;
            let at = |v: f32| y1 - ((y1 - y0) as f32 * v.clamp(0.0, 1.0)).round() as i32;
            let e = sh.eff(*p);
            if (e - n).abs() > 0.004 {
                c.rect_a(cx - 11, at(e), 22, 2, AMBER, 0.95);
            }
            let moved = (n - defs()[*p].def).abs() > 0.002;
            cap(c, cx, at(n), (w - 8).clamp(20, 30), 16, moved);
            c.text(&short(*p, n), cx, y0 - 22, Fnt::S, 1, CUT, 0);
            for (fp, badge) in f.focus {
                if fp == p {
                    c.circle(cx as f32, (*y1 + 32) as f32, 6.5, CUT);
                    c.circle(cx as f32, (*y1 + 32) as f32, 5.5, AMBER);
                    c.text(&badge.to_string(), cx, y1 + 26, Fnt::S, 1, CUT, 0);
                }
            }
        }
        Item::HFader { p, x0, x1, y } => {
            let n = sh.n(*p);
            let cx = *x0 + ((x1 - x0) as f32 * n).round() as i32;
            c.rrect(cx - 8, y - 12, 16, 24, 3.0, 0x1A140C);
            c.gradient(cx - 7, y - 11, 14, 22, 2.5, mix(CAP, WHITE, 0.3), mix(CAP, 0x6D6451, 0.55));
            c.rect_a(cx - 1, y - 9, 2, 18, AMBER, 1.0);
            c.text(&short(*p, n), (x0 + x1) / 2, y + 14, Fnt::S, 1, AMBER, 0);
            for (fp, badge) in f.focus {
                if fp == p {
                    c.circle((*x1 + 14) as f32, *y as f32, 6.5, AMBER);
                    c.text(&badge.to_string(), x1 + 14, y - 6, Fnt::S, 1, CUT, 0);
                }
            }
        }
        Item::Knob { p, cx, cy, r } => {
            let n = sh.n(*p);
            let focused = f.focus.iter().any(|(fp, _)| fp == p);
            knob(c, *cx, *cy, *r, n, focused);
            c.text(&short(*p, n), *cx as i32, (*cy + *r) as i32 + 21, Fnt::S, 1, AMBER, 0);
            for (fp, badge) in f.focus {
                if fp == p {
                    c.circle(cx + r + 8.0, cy - r, 6.5, AMBER);
                    c.text(&badge.to_string(), (cx + r + 8.0) as i32, (cy - r) as i32 - 6, Fnt::S, 1, CUT, 0);
                }
            }
        }
        Item::Button { lit, x, y, w, h, label, f: font } => {
            let on = match lit {
                Lit::Never | Lit::Cycle(_) => false,
                Lit::Choice(p, i) => pick_idx(*p, sh.n(*p)) == *i,
                Lit::Voice(q, v) => f.voice[*q].map(|k| k.0 == *v).unwrap_or(false),
                Lit::Tab(v) => *v == view,
                Lit::Sub(i) => *i == page,
            };
            let text = match lit {
                Lit::Cycle(p) if *p == G_OCT => format!("OCTAVE {}", pick_text(*p, sh.n(*p))),
                Lit::Cycle(p) if *p == G_RMODE => format!("RIB {}", pick_text(*p, sh.n(*p))),
                Lit::Cycle(p) => pick_text(*p, sh.n(*p)).to_string(),
                _ => label.clone(),
            };
            key(c, *x, *y, *w, *h, on, &text, *font);
        }
        Item::Readout { p, x, y, w, h } => {
            lcd(c, *x, *y, *w, *h, &format!("SPAN {}", show(*p, sh.n(*p))));
        }
        Item::Hero { kind, layer, x, y, w, h } => {
            c.rect_a(*x + 2, *y + 2, *w - 4, *h - 4, GLASS1, 0.55);
            match kind {
                Hero::Filter => filter_plot(c, *layer, *x + 6, *y + 22, *w - 12, *h - 44, f, true),
                Hero::Env => env_hero(c, *layer, *x, *y, *w, *h, f),
                Hero::Osc => osc_hero(c, *layer, *x, *y, *w, *h, f),
                Hero::Touch => touch_hero(c, *layer, *x, *y, *w, *h, f),
                Hero::Ensemble => ensemble_hero(c, *x, *y, *w, *h, f),
                Hero::Split => split_hero(c, *x, *y, *w, *h, f),
                Hero::PlayWindow => play_window(c, *layer, *x, *y, *w, *h, f),
            }
        }
        Item::Meters { x, y, w } => {
            for q in 0..2 {
                let yy = y + q as i32 * 8;
                c.rrect(*x, yy, *w, 6, 2.0, 0x050403);
                let fill = ((w - 2) as f32 * lv[q].clamp(0.0, 1.0)) as i32;
                c.rect_a(x + 1, yy + 1, fill, 4, if q == 0 { BRASS } else { SILVER }, 1.0);
                if hold[q] > 0.02 {
                    c.rect_a(x + 1 + ((w - 3) as f32 * hold[q].min(1.0)) as i32, yy + 1, 1, 4, WHITE, 0.9);
                }
            }
        }
        Item::Notes { x, y, w, h } => {
            let ks = held(sh);
            let mut s = ks.iter().take(3).map(|k| note_name(k.0)).collect::<Vec<_>>().join(" ");
            if ks.len() > 3 {
                s.push('+');
            }
            if s.is_empty() {
                s = "--".into();
            }
            lcd(c, *x, *y, *w, *h, &s);
        }
        Item::Voices { x, y, w: _, h: _ } => {
            let mask = sh.mask.load(Relaxed);
            for v in 0..8 {
                let (col, row) = (v % 4, v / 4);
                lamp(c, (*x + 13 + col as i32 * 26) as f32, (*y + 9 + row as i32 * 15) as f32, 4.0, mask & (1 << v) != 0);
            }
        }
        Item::Ribbon { x, y, w, h } => {
            let rx = sh.ribbon_x.get().clamp(0.0, 1.0);
            let px = *x + (*w as f32 * rx) as i32;
            if sh.ribbon_on.load(Relaxed) {
                c.rect_a(px - 14, *y, 28, *h, WHITE, 0.10);
                c.rect_a(px - 6, *y, 12, *h, WHITE, 0.14);
                c.rect_a(px - 1, *y, 3, *h, CUT, 0.9);
                c.circle(px as f32, (*y + *h / 2) as f32, 9.0, 0x050403);
                c.circle(px as f32, (*y + *h / 2) as f32, 7.0, AMBER);
                c.circle_a(px as f32 - 2.0, (*y + *h / 2) as f32 - 2.0, 3.0, WHITE, 0.6);
            } else {
                c.rect_a(px, *y + 20, 1, *h - 40, CUT, 0.4);
            }
        }
        Item::Bend { x0, x1, y } => {
            let b = sh.bend.get().clamp(-1.0, 1.0);
            c.rrect(x0 - 4, y - 3, x1 - x0 + 9, 7, 3.0, 0x050403);
            c.rrect(x0 - 3, y - 2, x1 - x0 + 7, 5, 2.0, 0x0F0C08);
            let cx = (x0 + x1) / 2 + (b * (x1 - x0) as f32 / 2.0) as i32;
            c.rrect(cx - 8, y - 12, 16, 24, 3.0, 0x1A140C);
            c.gradient(cx - 7, y - 11, 14, 22, 2.5, mix(CAP, WHITE, 0.3), mix(CAP, 0x6D6451, 0.55));
            c.rect_a(cx - 1, y - 9, 2, 18, if b.abs() > 0.02 { AMBER } else { 0x6E6246 }, 1.0);
        }
    }
}

impl Ui {
    pub fn new() -> Ui {
        Ui { view: View::Play, page: 0, cache: None, hold: [0.0; 2], level: [0.0; 2] }
    }

    fn ensure(&mut self) {
        let key = (self.view, self.page);
        if self.cache.as_ref().map(|c| c.key == key).unwrap_or(false) {
            return;
        }
        let mut c = Canvas::new(PW, PH);
        chassis(&mut c);
        let mut b = B { c: &mut c, zones: Vec::new(), items: Vec::new() };
        header(&mut b, self.view);
        match self.view {
            View::Play => play(&mut b),
            View::Layer(q) => layer_page(&mut b, q, self.page),
            View::Global => global(&mut b),
        }
        ribbon(&mut b);
        let B { zones, items, .. } = b;
        self.cache = Some(Cache { key, px: c.px, zones, items });
    }

    /// The layer the current view is about, if any.
    pub fn layer(&self) -> Option<usize> {
        match self.view {
            View::Layer(q) => Some(q),
            _ => None,
        }
    }

    pub fn set_view(&mut self, v: View) {
        if self.view != v {
            self.view = v;
            self.cache = None;
        }
    }

    pub fn set_page(&mut self, p: usize) {
        if self.page != p.min(3) {
            self.page = p.min(3);
            self.cache = None;
        }
    }

    pub fn zones(&mut self) -> Vec<Zone> {
        self.ensure();
        self.cache.as_ref().map(|c| c.zones.clone()).unwrap_or_default()
    }

    /// The topmost zone under the point.
    pub fn hit(&mut self, x: f32, y: f32) -> Option<Zone> {
        self.ensure();
        self.cache.as_ref()?.zones.iter().rev().find(|z| z.contains(x, y)).copied()
    }

    /// The parameters whose controls the current view shows.
    pub fn visible(&mut self) -> Vec<usize> {
        self.ensure();
        let mut v: Vec<usize> = self
            .cache
            .as_ref()
            .map(|c| {
                c.zones
                    .iter()
                    .filter_map(|z| match z.hit {
                        Hit::Fader(p) | Hit::HFader(p) | Hit::Knob(p) | Hit::Choice(p, _) | Hit::Cycle(p) => Some(p),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_unstable();
        v.dedup();
        v
    }

    pub fn render(&mut self, f: &Frame) -> Vec<u8> {
        self.ensure();
        for q in 0..2 {
            let pk = f.sh.peak[q].get().clamp(0.0, 1.5);
            let lv = (pk * 1.0).min(1.0);
            self.level[q] = if lv > self.level[q] { lv } else { self.level[q] * 0.85 + lv * 0.15 };
            self.hold[q] = if lv > self.hold[q] { lv } else { (self.hold[q] - 0.004).max(0.0) };
        }
        let cache = self.cache.as_ref().expect("cache built");
        let mut c = Canvas { px: cache.px.clone(), w: PW as i32, h: PH as i32 };
        for it in &cache.items {
            draw_item(&mut c, it, f, self.view, self.page, &self.level, &self.hold);
        }
        if !f.status.is_empty() {
            let w = text_w(f.status, Fnt::M, 1) + 28;
            c.rrect_a(400 - w / 2, 414, w, 24, 12.0, 0x050403, 0.92);
            c.rrect_line(400 - w / 2, 414, w, 24, 12.0, 1.0, mix(AMBER, BLACK, 0.4));
            c.text(f.status, 400, 418, Fnt::M, 1, AMBER, 0);
        }
        c.px
    }
}

impl Default for Ui {
    fn default() -> Self {
        Ui::new()
    }
}
