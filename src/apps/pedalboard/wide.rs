//! PEDALBOARD on the wide canvas: seven panels of 704 px. BOARD is the chain (ten slots, each a pedal key over its
//! footswitch), the routing, the input, the lane balance and the eight scenes one tap away. PEDAL is the pedal you are
//! working on: its footswitches, every dial and switch of its face as a slider, swap, clear and the move keys that take the
//! place of the old drag. EDIT is every control including the hidden dips, with the expression source, direction and
//! other end of each. ADD is the pedal picker, SCENES the scene slots, SETUP the levels, tempo, input, routing and the
//! output mode, TUNER the tuner. The board's name, MUTE and TAP stay put at the top of every panel. What is drawn and
//! what answers a touch come from the one list `build` returns, and the keys carry the classic picture's own `Act`, so
//! the touch logic is shared. The old 800 x 480 picture (`ui.rs`) is kept behind the "Layout" setting (Classic).

use super::board_view as bv;
use super::canvas::Canvas;
use super::capture;
use super::defs::{all, PedalDef};
use super::engine::{Shared, EMPTY, OUT_MODES, RAMP, SLOTS, SRC_NAMES};
use super::model::{Pitch, Scene, NOTE_NAMES, SCENES};
use super::picker::{self, F_ALL, F_FAV, F_RECENT, NFILT, ORDER, PER_PAGE};
use super::ui::{stereo_tag, Act, Ui, View};
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::wide_kit::*;
use crate::ui_kit::{self, text as draw_text, Face};
use std::sync::atomic::Ordering::Relaxed;

pub const P_BOARD: usize = 0;
pub const P_PEDAL: usize = 1;
pub const P_EDIT: usize = 2;
pub const P_ADD: usize = 3;
pub const P_SCENES: usize = 4;
pub const P_SETUP: usize = 5;
pub const P_TUNER: usize = 6;
pub const PANELS: [Panel; 7] = [
    Panel { name: "BOARD", width: PANEL_W },
    Panel { name: "PEDAL", width: PANEL_W },
    Panel { name: "EDIT", width: PANEL_W },
    Panel { name: "ADD", width: PANEL_W },
    Panel { name: "SCENES", width: PANEL_W },
    Panel { name: "SETUP", width: PANEL_W },
    Panel { name: "TUNER", width: PANEL_W },
];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: GAP, margin: MARGIN };

/// The classic view each panel stands for (the hardware keys work on it), and the panel of each view.
pub fn view_of(panel: usize) -> View {
    match panel {
        P_PEDAL => View::Face,
        P_EDIT => View::Edit,
        P_ADD => View::Browse,
        P_SCENES => View::Scenes,
        P_SETUP => View::Setup,
        P_TUNER => View::Tuner,
        _ => View::Board,
    }
}
pub fn panel_of_view(v: View) -> usize {
    match v {
        View::Board => P_BOARD,
        View::Face => P_PEDAL,
        View::Edit => P_EDIT,
        View::Browse => P_ADD,
        View::Scenes => P_SCENES,
        View::Setup => P_SETUP,
        View::Tuner => P_TUNER,
    }
}

/// What a key does: the classic picture's own action, or one of the few the wide canvas adds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WAct {
    Ui(Act),
    /// the pedal on the panel one place along the chain (-1 / +1)
    Move(i32),
    /// the tuner's reference pitch
    A4(i32),
    /// the rows of EDIT by pages
    Scroll(i32),
}

// slider ids: 0..=RAMP a control of the pedal on the panel, then the board's own
pub const S_IN: usize = 100;
pub const S_OUT: usize = 101;
pub const S_TEMPO: usize = 102;
pub const S_WET: usize = 103;
pub const S_BAL: usize = 104;
pub const S_WIDTH: usize = 105;
pub const S_PAN: usize = 106;
/// the other end of the expression sweep of control `i` is `S_TOE + i`
pub const S_TOE: usize = 200;
pub const C_OUT: usize = 1;
pub const C_TUNER: usize = 2;
/// Rows of EDIT on a page.
pub const EDIT_ROWS: usize = 4;

pub fn toe_act(id: usize) -> Option<Act> {
    (S_TOE..S_TOE + 16).contains(&id).then(|| Act::Toe(id - S_TOE))
}
pub fn board_act(id: usize) -> Option<Act> {
    Some(match id {
        S_IN => Act::InGain,
        S_OUT => Act::OutGain,
        S_TEMPO => Act::BpmSlide,
        S_WET => Act::Wet,
        S_BAL => Act::Bal,
        S_WIDTH => Act::Width,
        S_PAN => Act::PanOut,
        _ => return toe_act(id),
    })
}

/// What the picture shows of the app.
pub struct Model<'a> {
    pub sh: &'a Shared,
    pub ui: &'a Ui,
    pub scenes: &'a [Scene],
    pub cur_scene: Option<usize>,
    pub board: &'a str,
    pub board_count: usize,
    pub toast: &'a str,
    pub pitch: Option<Pitch>,
    pub cents: f32,
    pub a4: f32,
    pub tap_flash: bool,
}

fn ry(row: i32) -> i32 {
    TOP + row * PITCH
}

pub fn fit(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n.saturating_sub(1)).collect::<String>() + "."
    }
}

/// Positions a finger can pick on a slider: a switch's own count, 128 for a dial.
pub fn res_of(def: Option<&PedalDef>, i: usize) -> i32 {
    match def.and_then(|d| Ui::ctl_switch(d, i)) {
        Some(n) => n as i32,
        None => 128,
    }
}

fn pedal_slider(b: &mut Build<WAct>, m: &Model, def: &PedalDef, r: Rect, i: usize) {
    let slot = m.ui.slot;
    let n = m.sh.slots[slot].pos(i);
    let res = res_of(Some(def), i);
    let room = ((r.w - 22) / 8).max(6) as usize;
    let val = fit(&Ui::ctl_text(def, i, n), (room / 2 + 2).max(6));
    let name = fit(&Ui::ctl_name(def, i).to_uppercase(), room.saturating_sub(val.chars().count()).max(4));
    let badge = (m.ui.ctl == i) as u8;
    b.slider(r, i, &name, &val, n, res, (n * (res - 1) as f32).round() as i32, badge);
}

fn board_slider(b: &mut Build<WAct>, r: Rect, id: usize, name: &str, val: &str, n: f32) {
    let room = ((r.w - 22) / 8).max(6) as usize;
    let name = fit(name, room.saturating_sub(val.chars().count()).max(4));
    b.slider(r, id, &name, val, n.clamp(0.0, 1.0), 128, (n.clamp(0.0, 1.0) * 127.0).round() as i32, 0);
}

fn button(b: &mut Build<WAct>, r: Rect, label: &str, a: Act, on: bool) {
    b.btn(r, label, WAct::Ui(a), on, Tone::Plain);
}

pub fn build(m: &Model) -> Vec<Wd<WAct>> {
    let mut b = Build::new();
    header(&mut b, m);
    board(&mut b, m);
    pedal(&mut b, m);
    edit(&mut b, m);
    add(&mut b, m);
    scenes(&mut b, m);
    setup(&mut b, m);
    tuner(&mut b, m);
    b.ws
}

fn header(b: &mut Build<WAct>, m: &Model) {
    b.fixed(Rect::new(8, 0, 300, ROW), Kind::Btn { label: fit(m.board, 20), right: format!("{} BOARDS", m.board_count), on: false, tone: Tone::Plain, left: true }, Some(WAct::Ui(Act::Boards)));
    b.fixed_btn(Rect::new(312, 0, 88, ROW), "MUTE", WAct::Ui(Act::Mute), m.sh.mute.load(Relaxed), Tone::Plain);
    b.fixed_btn(Rect::new(404, 0, 88, ROW), "TAP", WAct::Ui(Act::Tap), m.tap_flash, Tone::Plain);
    let text = if m.toast.is_empty() { format!("{:.0} BPM", m.sh.bpm.get()) } else { fit(m.toast, 26) };
    b.fixed_text(Rect::new(500, 12, 292, 28), &text, if m.toast.is_empty() { Tone::Quiet } else { Tone::Plain }, false);
}

fn slot_def(m: &Model, slot: usize) -> Option<&'static PedalDef> {
    let k = m.sh.slots[slot.min(SLOTS - 1)].kind.load(std::sync::atomic::Ordering::Acquire);
    (k != EMPTY).then(|| all()[k])
}

fn board(b: &mut Build<WAct>, m: &Model) {
    let p = P_BOARD;
    // the ten pedals on their board, with the cables between them (what a finger does on it: `board_view`)
    b.custom(Rect::new(panel_x(p), bv::BOARD_Y, PANEL_W, bv::BOARD_H), bv::C_BOARD, true);
    let below = |mut r: Rect, k: i32| {
        r.y = bv::BELOW_Y + k * 60;
        r
    };
    let par = m.sh.parallel.load(Relaxed);
    let split = m.sh.split.load(Relaxed);
    let demo = m.sh.demo.load(Relaxed);
    let input = if !demo { "LIVE" } else if m.sh.bass.load(Relaxed) { "DEMO BASS" } else { "DEMO GTR" };
    button(b, below(cell(p, 0, 6, 4, TOP), 0), "SERIES", Act::Parallel(false), !par);
    button(b, below(cell(p, 1, 6, 4, TOP), 0), "PARALLEL", Act::Parallel(true), par);
    button(b, below(cell(p, 2, 6, 4, TOP), 0), input, Act::CycleInput, false);
    button(b, below(cell(p, 3, 6, 4, TOP), 0), if split { "A>L  B>R" } else { "MIX LANES" }, Act::Split(!split), split);
    let bal = m.sh.bal.get();
    board_slider(b, below(span(p, 4, 6, 4, TOP, 2, 1), 0), S_BAL, "LANE BAL", &format!("A{:.0} B{:.0}", (1.0 - bal) * 100.0, bal * 100.0), bal);
    for i in 0..SCENES {
        button(b, below(cell(p, i, 8, 5, TOP), 1), &format!("{}", i + 1), Act::SceneQuick(i), m.cur_scene == Some(i));
    }
}

fn pedal(b: &mut Build<WAct>, m: &Model) {
    let p = P_PEDAL;
    let x = panel_x(p);
    let slot = m.ui.slot;
    // the row of pedals with their cables: tap one to work on it, drag one sideways to move it along the chain
    b.custom(Rect::new(x, bv::STRIP_Y, PANEL_W, bv::STRIP_H), bv::C_STRIP, true);
    b.custom(Rect::new(x, bv::BODY_Y, PANEL_W, bv::BODY_H), bv::C_BODY, false);
    let Some(def) = slot_def(m, slot) else {
        button(b, Rect::new(x + 150, 230, 190, ROW), "ADD A PEDAL", Act::Swap, false);
        button(b, Rect::new(x + 364, 230, 190, ROW), "BOARD", Act::View(View::Board), false);
        return;
    };
    let ss = &m.sh.slots[slot];
    let hy = bv::HEAD_Y;
    button(b, Rect::new(x + 340, hy, 48, ROW), "<", Act::Prev, false);
    button(b, Rect::new(x + 392, hy, 48, ROW), ">", Act::Next, false);
    let byp = ss.bypass.load(Relaxed);
    b.btn(Rect::new(x + 444, hy, 84, ROW), if byp { "BYPASS" } else { "ON" }, WAct::Ui(Act::Foot(slot)), !byp, Tone::Accent);
    if let Some(aux) = def.aux {
        button(b, Rect::new(x + 532, hy, 84, ROW), &fit(&aux.to_uppercase(), 8), Act::Aux(slot), ss.aux.load(Relaxed));
    }
    button(b, Rect::new(x + 620, hy, 80, ROW), if ss.lane.load(Relaxed) == 0 { "LANE A" } else { "LANE B" }, Act::Lane(slot), false);
    let dials = bv::dial_ctls(def);
    for (k, &i) in dials.iter().enumerate() {
        b.custom(bv::dial_rect(x, k, dials.len()), bv::dial_id(dials.len(), i), true);
    }
    let ry = bv::ROW_Y;
    let key = |k: i32| Rect::new(x + 4 + k * 80, ry, 76, ROW);
    b.btn(key(0), "MOVE <", WAct::Move(-1), false, Tone::Plain);
    b.btn(key(1), "MOVE >", WAct::Move(1), false, Tone::Plain);
    button(b, key(2), "SWAP", Act::Swap, false);
    button(b, key(3), "EDIT", Act::Edit, false);
    button(b, key(4), "CLEAR", Act::Clear, false);
    if capture::is_capture(def) {
        button(b, key(5), "CAP <", Act::Cap(-1), false);
        button(b, key(6), "CAP >", Act::Cap(1), false);
    }
    b.custom(Rect::new(x + 568, ry, 132, ROW), bv::C_FOOT, true);
}

fn edit(b: &mut Build<WAct>, m: &Model) {
    let p = P_EDIT;
    let x = panel_x(p);
    let slot = m.ui.slot;
    let Some(def) = slot_def(m, slot) else {
        b.text(span(p, 0, 1, 1, TOP, 1, 1), "THIS SLOT IS EMPTY", Tone::Quiet, true);
        button(b, cell(p, 0, 4, 2, TOP), "ADD A PEDAL", Act::Swap, false);
        return;
    };
    let ss = &m.sh.slots[slot];
    let opts: [(String, bool, u8); 4] = [
        (String::from(if ss.bounce.load(Relaxed) { "RAMP BOUNCE" } else { "RAMP ONCE" }), ss.bounce.load(Relaxed), 0),
        (String::from(if ss.sweep_top.load(Relaxed) { "SWEEP TO MAX" } else { "SWEEP TO MIN" }), false, 1),
        (String::from("TAP RAMP"), ss.tap_ramp.load(Relaxed), 2),
        (format!("LANE {}", if ss.lane.load(Relaxed) == 0 { "A" } else { "B" }), false, 3),
    ];
    for (k, (label, on, id)) in opts.iter().enumerate() {
        button(b, cell(p, k, 5, 0, TOP), label, Act::Opt(*id), *on);
    }
    if let Some(aux) = def.aux {
        button(b, cell(p, 4, 5, 0, TOP), &fit(&aux.to_uppercase(), 12), Act::Opt(4), ss.aux.load(Relaxed));
    }
    let rows = Ui::edit_rows(def);
    let first = m.ui.edit_scroll.min(rows.len().saturating_sub(EDIT_ROWS));
    for (k, &i) in rows.iter().enumerate().skip(first).take(EDIT_ROWS) {
        let y = ry(1 + (k - first) as i32);
        pedal_slider(b, m, def, Rect::new(x, y, 300, ROW), i);
        if i == RAMP {
            b.text(Rect::new(x + 308, y + 12, 396, 28), "SETS THE SPEED OF EVERY RAMP CONTROL", Tone::Quiet, false);
            continue;
        }
        let src = ss.src[i].load(Relaxed) as usize;
        b.btn(Rect::new(x + 308, y, 84, ROW), SRC_NAMES[src.min(5)], WAct::Ui(Act::Src(i)), src != 0, Tone::Plain);
        if src != 0 {
            let fall = ss.fall[i].load(Relaxed);
            b.btn(Rect::new(x + 398, y, 84, ROW), if fall { "FALL" } else { "RISE" }, WAct::Ui(Act::Dir(i)), false, Tone::Plain);
            let t = ss.toe[i].get();
            let tn = if t >= 0.0 { t } else if ss.sweep_top.load(Relaxed) { 1.0 } else { 0.0 };
            board_slider(b, Rect::new(x + 488, y, 216, ROW), S_TOE + i, "OTHER END", &format!("{:.0}%", tn * 100.0), tn);
        } else {
            b.text(Rect::new(x + 398, y + 12, 306, 28), "NO EXPRESSION SOURCE", Tone::Quiet, false);
        }
    }
    b.btn(cell(p, 0, 6, 5, TOP), "PG UP", WAct::Scroll(-1), false, Tone::Plain);
    b.btn(cell(p, 1, 6, 5, TOP), "PG DN", WAct::Scroll(1), false, Tone::Plain);
    button(b, cell(p, 2, 6, 5, TOP), "DONE", Act::Back, false);
    button(b, cell(p, 3, 6, 5, TOP), "<", Act::Prev, false);
    button(b, cell(p, 4, 6, 5, TOP), ">", Act::Next, false);
    b.text(cell(p, 5, 6, 5, TOP), &format!("{}-{} OF {}", first + 1, (first + EDIT_ROWS).min(rows.len()), rows.len()), Tone::Quiet, false);
}

fn add(b: &mut Build<WAct>, m: &Model) {
    let p = P_ADD;
    for (n, &fl) in ORDER.iter().enumerate() {
        let label = match fl {
            F_ALL => "ALL".to_string(),
            F_FAV => "FAVS".to_string(),
            F_RECENT => "RECENT".to_string(),
            i => fit(&super::defs::Cat::ALL[i].name().replace("MODULATION", "MOD").replace(" & CAB", ""), 9),
        };
        button(b, cell(p, n % 7, 7, n / 7, TOP), &label, Act::Cat(fl), m.ui.cat == fl);
    }
    let list = m.ui.list();
    let pick = m.ui.pick.min(list.len().saturating_sub(1));
    let page = pick / PER_PAGE;
    let pages = list.len().div_ceil(PER_PAGE).max(1);
    if list.is_empty() {
        b.text(span(p, 0, 3, 2, TOP, 3, 1), "NO PEDALS HERE YET", Tone::Quiet, true);
    }
    for (j, &di) in list.iter().enumerate().skip(page * PER_PAGE).take(PER_PAGE) {
        let jj = j - page * PER_PAGE;
        let c = cell(p, jj % 3, 3, 2 + jj / 3, TOP);
        let d = all()[di];
        let fav = m.ui.favs.iter().any(|f| f == d.id);
        b.push(Rect::new(c.x, c.y, c.w - 52, c.h), Kind::Btn { label: fit(d.name, 16), right: String::new(), on: j == pick, tone: Tone::Plain, left: true }, Some(WAct::Ui(Act::Pick(j))));
        b.btn(Rect::new(c.x + c.w - 48, c.y, 48, c.h), "FAV", WAct::Ui(Act::Fav(j)), fav, Tone::Accent);
    }
    let n = list.len();
    b.text(cell(p, 2, 3, 4, TOP), &format!("SLOT {}  {} PEDAL{}", m.ui.slot + 1, n, if n == 1 { "" } else { "S" }), Tone::Quiet, false);
    button(b, cell(p, 0, 7, 5, TOP), "<", Act::Page(-1), false);
    b.text(cell(p, 1, 7, 5, TOP), &format!("{}/{}", page + 1, pages), Tone::Plain, false);
    button(b, cell(p, 2, 7, 5, TOP), ">", Act::Page(1), false);
    button(b, cell(p, 3, 7, 5, TOP), "A <", Act::Letter(-1), false);
    b.text(cell(p, 4, 7, 5, TOP), &if m.ui.letter == 0 { "ANY".to_string() } else { (m.ui.letter as char).to_string() }, Tone::Plain, false);
    button(b, cell(p, 5, 7, 5, TOP), "> Z", Act::Letter(1), false);
    button(b, cell(p, 6, 7, 5, TOP), "CANCEL", Act::Back, false);
    let _ = NFILT;
}

fn scenes(b: &mut Build<WAct>, m: &Model) {
    let p = P_SCENES;
    button(b, cell(p, 0, 6, 0, TOP), "RECALL", Act::SceneMode(false), !m.ui.scene_save);
    button(b, cell(p, 1, 6, 0, TOP), "SAVE", Act::SceneMode(true), m.ui.scene_save);
    b.text(span(p, 2, 6, 0, TOP, 4, 1), if m.ui.scene_save { "TAP A SCENE TO STORE THE BOARD IN IT" } else { "TAP A SCENE TO LOAD IT" }, Tone::Quiet, false);
    for i in 0..SCENES {
        let sc = m.scenes.get(i);
        let name = sc.map(|s| fit(&s.name, 14)).unwrap_or_default();
        let n = sc.map(|s| s.slots.iter().flatten().count()).unwrap_or(0);
        let r = span(p, i % 4, 4, 1 + 2 * (i / 4), TOP, 1, 2);
        b.push(r, Kind::Btn { label: format!("{}  {}", i + 1, name), right: String::new(), on: m.cur_scene == Some(i), tone: Tone::Plain, left: true }, Some(WAct::Ui(Act::Scene(i))));
        let _ = n;
    }
    b.text(span(p, 0, 1, 5, TOP, 1, 1), "THE SCENE KEEPS EVERY PEDAL, ITS SETTINGS, THE ORDER AND THE ROUTING", Tone::Quiet, false);
}

fn setup(b: &mut Build<WAct>, m: &Model) {
    let p = P_SETUP;
    let sh = m.sh;
    let wet = (sh.wet.get() + sh.mix_cv.get()).clamp(0.0, 1.0);
    let pan = sh.pan.get();
    let pan_txt = if (pan - 0.5).abs() < 0.01 { "CENTRE".to_string() } else if pan < 0.5 { format!("L {:.0}", (0.5 - pan) * 200.0) } else { format!("R {:.0}", (pan - 0.5) * 200.0) };
    let sl: [(usize, &str, String, f32); 7] = [
        (S_IN, "INPUT GAIN", format!("{:+.1} dB", sh.in_gain_db()), sh.in_norm.get()),
        (S_OUT, "OUTPUT", format!("{:+.1} dB", sh.out_gain_db()), sh.out_norm.get()),
        (S_TEMPO, "TEMPO", format!("{:.0} BPM", sh.bpm.get()), (sh.bpm.get() - 30.0) / 270.0),
        (S_WET, "WET MIX", format!("{:.0}%", wet * 100.0), sh.wet.get()),
        (S_BAL, "LANE BAL", format!("A{:.0} B{:.0}", (1.0 - sh.bal.get()) * 100.0, sh.bal.get() * 100.0), sh.bal.get()),
        (S_WIDTH, "WIDTH", format!("{:.0}%", sh.width.get() * 200.0), sh.width.get()),
        (S_PAN, "BALANCE", pan_txt, pan),
    ];
    for (k, (id, name, val, n)) in sl.iter().enumerate() {
        board_slider(b, cell(p, k % 3, 3, k / 3, TOP), *id, name, val, *n);
    }
    b.custom(span(p, 1, 3, 2, TOP, 2, 1), C_OUT, false);
    let demo = sh.demo.load(Relaxed);
    let bass = sh.bass.load(Relaxed);
    button(b, cell(p, 0, 4, 3, TOP), "DEMO GUITAR", Act::Source(true), demo && !bass);
    button(b, cell(p, 1, 4, 3, TOP), "DEMO BASS", Act::Bass, demo && bass);
    button(b, cell(p, 2, 4, 3, TOP), "LIVE INPUT", Act::Source(false), !demo);
    button(b, cell(p, 3, 4, 3, TOP), "PLAY AGAIN", Act::Replay, false);
    let par = sh.parallel.load(Relaxed);
    let split = sh.split.load(Relaxed);
    button(b, cell(p, 0, 4, 4, TOP), "SERIES", Act::Parallel(false), !par);
    button(b, cell(p, 1, 4, 4, TOP), "PARALLEL", Act::Parallel(true), par);
    button(b, cell(p, 2, 4, 4, TOP), "MIX LANES", Act::Split(false), !split);
    button(b, cell(p, 3, 4, 4, TOP), "A>L  B>R", Act::Split(true), split);
    let mode = sh.out_mode.load(Relaxed).min(2);
    for k in 0..3u8 {
        button(b, cell(p, k as usize, 4, 5, TOP), OUT_MODES[k as usize], Act::OutMode(k), mode == k);
    }
    b.text(cell(p, 3, 4, 5, TOP), ["ONE CHANNEL", "TRUE STEREO", "PING-PONG + WIDE"][mode as usize], Tone::Quiet, false);
}

fn tuner(b: &mut Build<WAct>, m: &Model) {
    let p = P_TUNER;
    b.custom(Rect::new(panel_x(p), ry(0), PANEL_W, 5 * PITCH - 2), C_TUNER, false);
    b.btn(cell(p, 0, 4, 5, TOP), "A4 -", WAct::A4(-1), false, Tone::Plain);
    b.text(cell(p, 1, 4, 5, TOP), &format!("A4 = {:.0} HZ", m.a4), Tone::Plain, false);
    b.btn(cell(p, 2, 4, 5, TOP), "A4 +", WAct::A4(1), false, Tone::Plain);
    b.btn(cell(p, 3, 4, 5, TOP), "MUTE OUTPUT", WAct::Ui(Act::Mute), m.sh.mute.load(Relaxed), Tone::Plain);
}

/// The pedal controls the D-pad and the knobs walk on a panel (the same list the classic screen walks).
pub fn focus_ctls(ws: &[Wd<WAct>], panel: usize) -> Vec<usize> {
    ws.iter()
        .filter(|w| !w.fixed && w.r.x >= panel_x(panel) && w.r.x < panel_x(panel) + PANEL_W)
        .filter_map(|w| match w.kind {
            Kind::Slider { id, .. } if id <= RAMP => Some(id),
            Kind::Custom { id, .. } => bv::is_dial(id).map(|(ctl, _)| ctl),
            _ => None,
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------ the pictures

/// What the app paints itself: the output meters and the tuner.
pub struct Paint<'a> {
    pub sh: &'a Shared,
    pub pitch: Option<Pitch>,
    pub cents: f32,
    pub a4: f32,
    /// the pedal on the PEDAL panel, its place on the board, the one the board's cursor is on
    pub slot: usize,
    pub pos: usize,
    pub cursor: usize,
    /// the control a finger is turning (or the D-pad is on)
    pub ctl: usize,
    pub held: bool,
    pub drag: Option<bv::DragView>,
}

pub fn paint_custom(c: &mut Canvas, r: Rect, id: usize, p: &Paint) {
    if id == C_OUT || id == C_TUNER {
        ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
    }
    match id {
        bv::C_STRIP => bv::paint_strip(c, r, p.sh, p.cursor, p.drag),
        bv::C_BOARD => bv::paint_board(c, r, p.sh, p.cursor, p.drag),
        bv::C_BODY => bv::paint_body(c, r, p.sh, p.slot, p.pos),
        bv::C_FOOT => bv::paint_foot(c, r, p.sh, p.slot),
        _ if bv::is_dial(id).is_some() => {
            let (ctl, small) = bv::is_dial(id).unwrap();
            bv::paint_dial(c, r, p.sh, p.slot, ctl, small, p.ctl == ctl, p.held && p.ctl == ctl);
        }
        C_OUT => {
            let sh = p.sh;
            let lvl = |v: f32| ((20.0 * v.max(1e-4).log10() + 48.0) / 48.0).clamp(0.0, 1.0);
            for (k, (name, v)) in [("L", sh.out_peak_l.get()), ("R", sh.out_peak_r.get())].iter().enumerate() {
                let y = r.y + 10 + k as i32 * 18;
                draw_text(c, name, r.x + 12, y + 12, Face::R14, DIM, -1, 0.0);
                c.rect(r.x + 34, y + 3, r.w - 200, 10, LINE);
                c.rect(r.x + 34, y + 3, ((r.w - 200) as f32 * lvl(*v)) as i32, 10, accent());
            }
            let (tag, _) = stereo_tag(sh);
            draw_text(c, tag, r.x + r.w - 12, r.y + 22, Face::M14, INK, 1, 0.0);
            draw_text(c, &format!("CORR {:+.2}   CPU {:.0}%", sh.corr.get(), sh.cpu.get() * 100.0), r.x + r.w - 12, r.y + 40, Face::R14, DIM, 1, 0.0);
        }
        C_TUNER => {
            let mid = r.x + r.w / 2;
            match p.pitch {
                Some(pt) => {
                    let near = pt.cents.abs() < 5.0;
                    let col = if near { WHITE } else { accent() };
                    draw_text(c, NOTE_NAMES[pt.note], r.x + 24, r.y + 92, Face::C46, col, -1, 0.0);
                    draw_text(c, &format!("{:.1} HZ", pt.hz), r.x + r.w - 20, r.y + 40, Face::C24, INK, 1, 0.0);
                    draw_text(c, &format!("{:+.0} CENTS", pt.cents), r.x + r.w - 20, r.y + 70, Face::M14, DIM, 1, 0.0);
                    draw_text(c, if near { "IN TUNE" } else if pt.cents < 0.0 { "TUNE UP" } else { "TUNE DOWN" }, r.x + r.w - 20, r.y + 100, Face::C24, col, 1, 0.0);
                    let needle = mid + ((p.cents.clamp(-50.0, 50.0) / 50.0) * (r.w as f32 / 2.0 - 40.0)) as i32;
                    c.rect(needle - 3, r.y + 176, 6, 54, col);
                }
                None => {
                    draw_text(c, "PLAY A SINGLE STRING", mid, r.y + 56, Face::C24, DIM, 0, 0.0);
                    draw_text(c, "READS THE BOARD INPUT, SO A HOT DRIVE PEDAL DOES NOT MATTER", mid, r.y + 88, Face::R14, DIM, 0, 0.0);
                }
            }
            for (k, (n, midi)) in [("E", 40), ("A", 45), ("D", 50), ("G", 55), ("B", 59), ("E", 64)].iter().enumerate() {
                let on = p.pitch.map(|pt| (pt.midi - midi).abs() <= 1).unwrap_or(false);
                let w = (r.w - 40) / 6 - 8;
                let x = r.x + 20 + k as i32 * ((r.w - 40) / 6);
                ui_kit::tile(c, x, r.y + 118, w, 44, 6.0, if on { accent() } else { LINE });
                draw_text(c, n, x + w / 2, r.y + 148, Face::C24, if on { WHITE } else { DIM }, 0, 0.0);
            }
            c.rect(r.x + 20, r.y + 226, r.w - 40, 2, LINE);
            for t in -5i32..=5 {
                let x = mid + t * ((r.w - 80) / 10);
                c.rect(x - 1, r.y + 206, 2, if t == 0 { 26 } else { 14 }, if t == 0 { WHITE } else { DIM });
            }
            let _ = p.a4;
        }
        _ => {}
    }
}
