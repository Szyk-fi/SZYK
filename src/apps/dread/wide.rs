//! DREAD on the wide canvas: fifteen panels of 704 px. PERFORM has the five macros, the play mode, the arpeggiator key
//! and a window onto the visualiser; VOICE the play and arpeggiator controls; CHAIN the fourteen blocks of the signal
//! chain (tap one to mute it or bring it back); OSC A and OSC B, TEXTURE (sub, noise, choir, metal), FILTER and DRIVE
//! are the sound; ENVELOPES and LFO the movement, MATRIX and MATRIX 2 the twelve modulation slots; SPACE holds the
//! effects and the output; VIZ is the full visualiser; PRESETS is the browser. The preset bar (previous, name, star,
//! next, the level) stays put at the top of every panel. Every control of the app is on a slider or a button of 48 px
//! or more, a finger held still on a slider drops into fine adjust (`ui_kit::fine`), a double tap resets it, and what is
//! drawn and what answers a touch come from the one list `build` returns. The old 800 x 480 picture (`ui.rs`) is kept
//! behind the "Layout" setting (Classic).

use super::browse::Browse;
use super::engine::Shared;
use super::params::{defs, ix, is_pick, mx, show, steps, MACRO_NAMES, MACROS, P};
use super::ui::{chain_active, Cmd, Extra, Frame, Ui, CHAIN};
use std::sync::atomic::Ordering::Relaxed;
use super::viz;
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::wide_kit::*;
use crate::ui_kit::{self, text as draw_text, Face};

pub const P_PERFORM: usize = 0;
pub const P_VOICE: usize = 1;
pub const P_CHAIN: usize = 2;
pub const P_OSCA: usize = 3;
pub const P_OSCB: usize = 4;
pub const P_TEXTURE: usize = 5;
pub const P_FILTER: usize = 6;
pub const P_DRIVE: usize = 7;
pub const P_ENV: usize = 8;
pub const P_LFO: usize = 9;
pub const P_MAT1: usize = 10;
pub const P_MAT2: usize = 11;
pub const P_SPACE: usize = 12;
pub const P_VIZ: usize = 13;
pub const P_BROWSER: usize = 14;
pub const PANELS: [Panel; 15] = [
    Panel { name: "PERFORM", width: PANEL_W },
    Panel { name: "VOICE", width: PANEL_W },
    Panel { name: "CHAIN", width: PANEL_W },
    Panel { name: "OSC A", width: PANEL_W },
    Panel { name: "OSC B", width: PANEL_W },
    Panel { name: "TEXTURE", width: PANEL_W },
    Panel { name: "FILTER", width: PANEL_W },
    Panel { name: "DRIVE", width: PANEL_W },
    Panel { name: "ENVELOPES", width: PANEL_W },
    Panel { name: "LFO", width: PANEL_W },
    Panel { name: "MATRIX", width: PANEL_W },
    Panel { name: "MATRIX 2", width: PANEL_W },
    Panel { name: "SPACE", width: PANEL_W },
    Panel { name: "VIZ", width: PANEL_W },
    Panel { name: "PRESETS", width: PANEL_W },
];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: GAP, margin: MARGIN };

/// What a button does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Cmd(Cmd),
    /// the arpeggiator key
    Arp,
    /// a block of the signal chain
    Chain(usize),
    /// bring a panel into view
    Goto(usize),
    /// the browser list by whole pages
    Scroll(i32),
    /// a visualiser view
    Viz(usize),
}

// the pictures the app paints itself
pub const C_ENV: usize = 100; // 100..=102
pub const C_RESP: usize = 103;
pub const C_TRANSFER: usize = 104;
pub const C_LFO: usize = 105; // 105..=107
pub const C_FORMANT: usize = 108;
pub const C_NOISE: usize = 109;
pub const C_SUB: usize = 110;
pub const C_METAL: usize = 111;
pub const C_LIMITER: usize = 112;
pub const C_FAN: usize = 113; // 113, 114
pub const C_WINDOW: usize = 115;
pub const C_VIZ: usize = 120;
pub const C_METER: usize = 121;

/// How many rows of the browser's list are on its panel.
pub const LIST_ROWS: usize = 3;

pub fn extra_of(id: usize) -> Option<Extra> {
    Some(match id {
        100..=102 => Extra::Env(id - C_ENV),
        C_RESP => Extra::FilterResp,
        C_TRANSFER => Extra::Transfer,
        105..=107 => Extra::Lfo(id - C_LFO),
        C_FORMANT => Extra::Formant,
        C_NOISE => Extra::NoiseSlope,
        C_SUB => Extra::SubWave,
        C_METAL => Extra::MetalComb,
        C_LIMITER => Extra::Limiter,
        113 | 114 => Extra::UnisonFan(id - C_FAN),
        C_WINDOW => Extra::Viz,
        _ => return None,
    })
}

/// What the picture shows of the app.
pub struct Model<'a> {
    pub sh: &'a Shared,
    pub ui: &'a Ui,
    pub br: &'a Browse,
    /// the first row of the browser list that is on the panel
    pub bscroll: usize,
    pub status: &'a str,
}

/// How many positions a finger can pick on a control's slider: a choice's own count, 128 for the rest. More positions
/// than pixels is what turns fine adjust on.
pub fn res_of(p: usize) -> i32 {
    if is_pick(p) {
        steps(p) as i32
    } else {
        128
    }
}

fn ry(row: i32) -> i32 {
    TOP + row * PITCH
}

fn fit(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n.saturating_sub(1)).collect::<String>() + "."
    }
}

/// The caption of a control: its label, the matrix slots reading "SOURCE 1".
fn name_of(i: usize) -> String {
    defs()[i].label.to_uppercase()
}

fn sl(b: &mut Build<Act>, m: &Model, r: Rect, p: usize, cap: Option<&str>) {
    let n = m.sh.n(p);
    let res = res_of(p);
    let room = ((r.w - 22) / 8).max(6) as usize;
    let val = fit(&show(p, n), (room / 2 + 2).max(6));
    let name = fit(&cap.map(|c| c.to_string()).unwrap_or_else(|| name_of(p)), room.saturating_sub(val.chars().count()).max(4));
    let badge = (m.ui.focused_param() == Some(p)) as u8;
    b.slider(r, p, &name, &val, n, res, (n * (res - 1) as f32).round() as i32, badge);
}

fn row_of(b: &mut Build<Act>, m: &Model, panel: usize, cols: usize, row: usize, ps: &[P]) {
    for (i, p) in ps.iter().enumerate() {
        sl(b, m, cell(panel, i % cols, cols, row + i / cols, TOP), ix(*p), None);
    }
}

pub fn build(m: &Model) -> Vec<Wd<Act>> {
    let mut b = Build::new();
    header(&mut b, m);
    perform(&mut b, m);
    voice(&mut b, m);
    chain(&mut b, m);
    osc(&mut b, m, P_OSCA, 0);
    osc(&mut b, m, P_OSCB, 1);
    texture(&mut b, m);
    filter(&mut b, m);
    drive(&mut b, m);
    envelopes(&mut b, m);
    lfo(&mut b, m);
    matrix(&mut b, m, P_MAT1, 0);
    matrix(&mut b, m, P_MAT2, 1);
    space(&mut b, m);
    viz_panel(&mut b, m);
    browser(&mut b, m);
    b.ws
}

fn header(b: &mut Build<Act>, m: &Model) {
    let br = m.br;
    b.fixed_btn(Rect::new(8, 0, 48, ROW), "<", Act::Cmd(Cmd::Step(-1)), false, Tone::Plain);
    let name = if br.edited() { format!("* {}", fit(&br.name(), 22)) } else { fit(&br.name(), 24) };
    b.fixed(Rect::new(60, 0, 330, ROW), Kind::Btn { label: name, right: fit(&br.category_of_current().to_uppercase(), 10), on: false, tone: Tone::Plain, left: true }, Some(Act::Goto(P_BROWSER)));
    b.fixed_btn(Rect::new(394, 0, 48, ROW), "FAV", Act::Cmd(Cmd::FavCur), br.current_is_fav(), Tone::Plain);
    b.fixed_btn(Rect::new(446, 0, 48, ROW), ">", Act::Cmd(Cmd::Step(1)), false, Tone::Plain);
    b.fixed(Rect::new(498, 0, 120, ROW), Kind::Custom { id: C_METER, touch: false }, None);
    let voices = m.sh.voices.load(Relaxed);
    let text = if m.status.is_empty() { format!("V{voices:02}") } else { fit(m.status, 20) };
    b.fixed_text(Rect::new(626, 12, 168, 28), &text, if m.status.is_empty() { Tone::Quiet } else { Tone::Plain }, false);
}

fn perform(b: &mut Build<Act>, m: &Model) {
    let p = P_PERFORM;
    for (i, mac) in MACROS.iter().enumerate() {
        sl(b, m, span(p, 0, 4, i, TOP, 2, 1), ix(*mac), Some(MACRO_NAMES[i]));
    }
    sl(b, m, span(p, 2, 4, 0, TOP, 2, 1), ix(P::Mode), None);
    b.btn(cell(p, 2, 4, 1, TOP), "ARP", Act::Arp, m.sh.pick(ix(P::Mode)) == 4, Tone::Plain);
    b.btn(cell(p, 3, 4, 1, TOP), &fit(&m.br.cat_label().to_uppercase(), 14), Act::Cmd(Cmd::CatStep(1)), false, Tone::Plain);
    b.custom(span(p, 2, 4, 2, TOP, 2, 4), C_WINDOW, true);
}

fn voice(b: &mut Build<Act>, m: &Model) {
    let p = P_VOICE;
    row_of(b, m, p, 3, 0, &[P::Level, P::Mode, P::Voices, P::Glide, P::Transpose, P::Drift, P::Scale, P::Root, P::Octave, P::ArpRate, P::ArpDir, P::ArpOct, P::ArpGate, P::ArpPattern, P::ArpSwing]);
    b.btn(cell(p, 0, 3, 5, TOP), "ARP", Act::Arp, m.sh.pick(ix(P::Mode)) == 4, Tone::Plain);
    b.btn(span(p, 1, 3, 5, TOP, 2, 1), &format!("CATEGORY  {}", fit(&m.br.cat_label().to_uppercase(), 16)), Act::Cmd(Cmd::CatStep(1)), false, Tone::Plain);
}

fn chain(b: &mut Build<Act>, m: &Model) {
    let p = P_CHAIN;
    for i in 0..CHAIN.len() {
        let on = chain_active(m.sh, i);
        b.btn(span(p, i % 5, 5, (i / 5) * 2, TOP, 1, 2), CHAIN[i].0, Act::Chain(i), on, if on { Tone::Plain } else { Tone::Quiet });
    }
    b.text(span(p, 4, 5, 4, TOP, 1, 2), "TAP A BLOCK TO MUTE IT", Tone::Quiet, false);
}

fn osc(b: &mut Build<Act>, m: &Model, panel: usize, o: usize) {
    let a = [P::AWave, P::ALevel, P::AOct, P::AVoices, P::ADetune, P::ASpread, P::ATable, P::APw, P::AFm, P::AFmRatio];
    let bb = [P::BWave, P::BLevel, P::BOct, P::BTune, P::BVoices, P::BDetune, P::BSpread, P::BTable, P::BPw, P::BFm, P::BFmRatio];
    row_of(b, m, panel, 4, 0, if o == 0 { &a[..] } else { &bb[..] });
    b.custom(span(panel, 0, 4, 3, TOP, 4, 3), C_FAN + o, false);
}

fn texture(b: &mut Build<Act>, m: &Model) {
    let p = P_TEXTURE;
    row_of(b, m, p, 4, 0, &[P::SubLevel, P::SubOct, P::NoiseLevel, P::NoiseColor, P::ChoirLevel, P::Vowel, P::ChoirShift]);
    row_of(b, m, p, 4, 2, &[P::MetalLevel, P::MetalDecay, P::MetalTone, P::MetalOct]);
    for (i, id) in [C_SUB, C_NOISE, C_FORMANT, C_METAL].iter().enumerate() {
        b.custom(span(p, i, 4, 3, TOP, 1, 3), *id, false);
    }
}

fn filter(b: &mut Build<Act>, m: &Model) {
    let p = P_FILTER;
    row_of(b, m, p, 4, 0, &[P::FiltMode, P::Cutoff, P::Reso, P::FiltDrive, P::FiltEnv, P::KeyTrack, P::F2Mode, P::F2Freq, P::F2Res, P::F2Mix]);
    b.custom(span(p, 0, 4, 3, TOP, 4, 3), C_RESP, false);
}

fn drive(b: &mut Build<Act>, m: &Model) {
    let p = P_DRIVE;
    row_of(b, m, p, 4, 0, &[P::Drive, P::Fold, P::Impact, P::GritMix, P::GritBits, P::GritRate]);
    b.custom(span(p, 0, 4, 2, TOP, 4, 4), C_TRANSFER, false);
}

fn envelopes(b: &mut Build<Act>, m: &Model) {
    let p = P_ENV;
    let groups = [[P::AmpA, P::AmpD, P::AmpS, P::AmpR], [P::FltA, P::FltD, P::FltS, P::FltR], [P::ModA, P::ModD, P::ModS, P::ModR]];
    for (g, ps) in groups.iter().enumerate() {
        b.custom(span(p, g, 3, 0, TOP, 1, 2), C_ENV + g, false);
        for (i, q) in ps.iter().enumerate() {
            sl(b, m, cell(p, g, 3, 2 + i, TOP), ix(*q), None);
        }
    }
}

fn lfo(b: &mut Build<Act>, m: &Model) {
    let p = P_LFO;
    for g in 0..3 {
        b.custom(span(p, g, 3, 0, TOP, 1, 3), C_LFO + g, false);
    }
    row_of(b, m, p, 3, 3, &[P::Lfo1Rate, P::Lfo1Shape, P::Lfo1Sync, P::Lfo2Rate, P::Lfo2Shape, P::EvolveRate]);
}

fn matrix(b: &mut Build<Act>, m: &Model, panel: usize, half: usize) {
    let x = panel_x(panel);
    for r in 0..6 {
        let slot = half * 6 + r;
        let y = ry(r as i32);
        b.text(Rect::new(x, y + 12, 34, 28), &format!("{}", slot + 1), Tone::Quiet, true);
        sl(b, m, Rect::new(x + 38, y, 196, ROW), mx(slot, 0), Some("SOURCE"));
        sl(b, m, Rect::new(x + 240, y, 236, ROW), mx(slot, 1), Some("TARGET"));
        sl(b, m, Rect::new(x + 482, y, 222, ROW), mx(slot, 2), Some("AMOUNT"));
    }
}

fn space(b: &mut Build<Act>, m: &Model) {
    let p = P_SPACE;
    // 23 controls flowed over five columns, so each caption keeps its group word; the limiter picture takes the last row
    row_of(b, m, p, 5, 0, &[P::EnsMix, P::EnsDepth, P::EnsRate, P::SpecFreeze, P::SpecMix, P::DlyMix, P::DlyTime, P::DlyFdbk, P::DlyTone, P::DlySpread, P::HallMix, P::HallDecay, P::HallSize, P::HallDamp, P::HallPre, P::HallFreeze, P::AbyssMix, P::AbyssDecay, P::AbyssShimmer, P::AbyssPitch, P::AbyssFreeze, P::Width, P::Ceiling]);
    b.custom(span(p, 0, 5, 5, TOP, 5, 1), C_LIMITER, false);
}

fn viz_panel(b: &mut Build<Act>, m: &Model) {
    let p = P_VIZ;
    b.custom(Rect::new(panel_x(p), ry(0), PANEL_W, 5 * PITCH - 2), C_VIZ, true);
    for (i, name) in viz::MODES.iter().enumerate() {
        b.btn(cell(p, i, 5, 5, TOP), name, Act::Viz(i), m.ui.viz_mode == i, Tone::Plain);
    }
}

fn browser(b: &mut Build<Act>, m: &Model) {
    let p = P_BROWSER;
    let x = panel_x(p);
    let br = m.br;
    for k in 0..br.n_chips().min(12) {
        let name = if k == 1 { "FAVS".to_string() } else { fit(&br.chip_label(k).to_uppercase(), 11) };
        b.btn(cell(p, k % 6, 6, k / 6, TOP), &name, Act::Cmd(Cmd::CatSet(k)), br.cat == k, Tone::Plain);
    }
    let list = &m.ui.blist;
    if list.is_empty() {
        b.text(Rect::new(x, ry(3), PANEL_W, 30), "NO PRESETS HERE YET", Tone::Quiet, false);
    }
    let start = m.bscroll.min(list.len().saturating_sub(LIST_ROWS));
    for r in 0..LIST_ROWS {
        let Some(&idx) = list.get(start + r) else { continue };
        let cur = m.ui.bcur == Some(idx);
        let mut cat = br.preset_category(idx).to_uppercase();
        if cur && br.edited() {
            cat.push_str(" *");
        }
        b.push(Rect::new(x, ry(2 + r as i32), 646, ROW), Kind::Btn { label: fit(br.preset_name(idx), 30), right: fit(&cat, 12), on: cur, tone: Tone::Plain, left: true }, Some(Act::Cmd(Cmd::Load(idx))));
        b.btn(Rect::new(x + 652, ry(2 + r as i32), 52, ROW), "FAV", Act::Cmd(Cmd::Fav(idx)), br.is_fav(idx), Tone::Plain);
    }
    let btns: [(&str, Act, bool); 6] = [
        ("PG UP", Act::Scroll(-1), false),
        ("PG DN", Act::Scroll(1), false),
        ("RANDOM", Act::Cmd(Cmd::Random), false),
        ("INIT", Act::Cmd(Cmd::Init), false),
        ("USER/SAVE", Act::Cmd(Cmd::Sheet), false),
        (if br.audition() { "AUDITION ON" } else { "AUDITION" }, Act::Cmd(Cmd::Audition), br.audition()),
    ];
    for (i, (t, a, on)) in btns.iter().enumerate() {
        b.btn(cell(p, i, 6, 5, TOP), t, *a, *on, Tone::Plain);
    }
}

/// The parameters the D-pad and the knobs work on, on a panel.
pub fn focus_params(ws: &[Wd<Act>], panel_ix: usize) -> Vec<usize> {
    ws.iter()
        .filter(|w| !w.fixed && w.r.x >= panel_x(panel_ix) && w.r.x < panel_x(panel_ix) + PANEL_W)
        .filter_map(|w| match w.kind {
            Kind::Slider { id, .. } => Some(id),
            _ => None,
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------ the pictures

/// Paints the app's own pictures (the curves of `ui.rs`, the visualiser, the level).
pub fn paint_custom(c: &mut Canvas, r: Rect, id: usize, ui: &mut Ui, f: &Frame) {
    if let Some(e) = extra_of(id) {
        ui.paint_extra(c, e, super::ui::Rect::new(r.x, r.y, r.w, r.h), f);
        return;
    }
    match id {
        C_VIZ => {
            ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, 0x030303);
            ui.viz.draw(c, r.x + 4, r.y + 4, r.w - 8, r.h - 8, ui.viz_mode);
            super::ui::scanlines(c, r.x + 4, r.y + 4, r.w - 8, r.h - 8, 0.8);
            let info = format!("{}  TAP FOR THE NEXT VIEW", viz::MODES[ui.viz_mode]);
            draw_text(c, &info, r.x + 14, r.y + 22, Face::S14, INK, -1, 0.0);
        }
        C_METER => {
            ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
            let db = 20.0 * f.sh.peak.get().max(1e-4).log10();
            let lit = (((db + 48.0) / 48.0).clamp(0.0, 1.0) * 10.0).round() as i32;
            for s in 0..10 {
                c.rect(r.x + 10 + s * 10, r.y + 16, 7, r.h - 32, if s < lit { if s >= 9 { accent() } else { INK } } else { LINE });
            }
        }
        _ => {}
    }
}
