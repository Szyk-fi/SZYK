//! POMPLEMOUSE on the wide canvas: eleven panels of 704 px. MODELS picks the two layers' voices, A and B are one panel
//! each (a live picture of the voice over all twenty of its controls), ARP and SEQ hold the arpeggiator and the
//! sixteen-step note sequencer, DRUMS and DRUMS 2 the drum lanes (four each, the accent row on both), ECHO, SPACE and
//! MASTER are the effects with a picture each, SCENES the eight scene slots. Every control of the app is on a slider or a
//! button of 48 px or more (the step and lane cells are smaller: sixteen steps share 704 px), a finger held still on a
//! slider drops into fine adjust (`ui_kit::fine`), and what is drawn and what answers a touch come from the one list
//! `build` returns. The buttons carry the app's own `Hit`, so the touch logic is the classic picture's. The old 800 x 480
//! picture (`ui.rs`) is kept behind the "Layout" setting (Classic).

use super::engine::Shared;
use super::m_boom::{LANES, LANE_NAMES, LANE_NAMES_SNAP};
use super::params::*;
use super::seq::{unpack_step, Step};
use super::ui::{fit, Hit, StepOp, Ui, View};
use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::wide_kit::*;
use crate::ui_kit::{self, text as draw_text, Face};
use std::sync::atomic::Ordering::Relaxed;

pub const P_MODELS: usize = 0;
pub const P_A: usize = 1;
pub const P_B: usize = 2;
pub const P_ARP: usize = 3;
pub const P_SEQ: usize = 4;
pub const P_DR1: usize = 5;
pub const P_DR2: usize = 6;
pub const P_ECHO: usize = 7;
pub const P_SPACE: usize = 8;
pub const P_MASTER: usize = 9;
pub const P_SCENES: usize = 10;
pub const PANELS: [Panel; 11] = [
    Panel { name: "MODELS", width: PANEL_W },
    Panel { name: "A", width: PANEL_W },
    Panel { name: "B", width: PANEL_W },
    Panel { name: "ARP", width: PANEL_W },
    Panel { name: "SEQ", width: PANEL_W },
    Panel { name: "DRUMS", width: PANEL_W },
    Panel { name: "DRUMS 2", width: PANEL_W },
    Panel { name: "ECHO", width: PANEL_W },
    Panel { name: "SPACE", width: PANEL_W },
    Panel { name: "MASTER", width: PANEL_W },
    Panel { name: "SCENES", width: PANEL_W },
];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: GAP, margin: MARGIN };

/// The classic view a panel belongs to (the hardware keys and knobs work on it).
pub fn view_of(panel: usize) -> View {
    match panel {
        P_MODELS => View::Models,
        P_A | P_B => View::Panel,
        P_ARP => View::Arp,
        P_SEQ | P_DR1 | P_DR2 => View::Seq,
        P_ECHO | P_SPACE | P_MASTER => View::Fx,
        _ => View::Scenes,
    }
}

// the widgets the app paints itself
pub const C_BPM: usize = 1;
pub const C_HERO: usize = 10; // 10 = layer A, 11 = layer B
pub const C_KEYS: usize = 12;
pub const C_HIST: usize = 13;
pub const C_STEPS: usize = 14;
pub const C_LANES: usize = 16; // 16, 17: the two halves
pub const C_ECHO: usize = 20;
pub const C_SPACE: usize = 21;
pub const C_MASTER: usize = 22;

const LABEL_W: i32 = 56;

/// What the picture shows of the app.
pub struct Model<'a> {
    pub sh: &'a Shared,
    pub ui: &'a Ui,
    pub v: &'a [f32],
    pub used: [bool; SCENES],
    pub names: &'a [String; SCENES],
    pub morph: Option<(usize, f32)>,
    pub armed: bool,
    pub status: &'a str,
}

impl Model<'_> {
    fn models(&self) -> [usize; 2] {
        [pick_of(N_MODELS, self.v[G_MODEL_A]), pick_of(N_MODELS, self.v[G_MODEL_B])]
    }
    fn engine(&self) -> [usize; 2] {
        engine_of(self.v, self.models())
    }
}

fn engine_of(v: &[f32], m: [usize; 2]) -> [usize; 2] {
    let e = |l: usize| {
        if m[l] == 8 {
            let p = panel(l, super::m_pocket::ENGINE);
            real_k(kind_of(p, m), v[p]) as usize
        } else {
            0
        }
    };
    [e(0), e(1)]
}

/// How many positions a finger can pick on a control's slider: a stepped control's own count, 128 for the rest. More
/// positions than pixels is what turns fine adjust on.
pub fn res_of(p: usize, m: [usize; 2]) -> i32 {
    let st = steps_k(kind_of(p, m));
    if st > 0 && st <= 40 {
        st as i32
    } else {
        128
    }
}

fn ry(row: i32) -> i32 {
    TOP + row * PITCH
}

fn sl(b: &mut Build<Hit>, m: &Model, r: Rect, p: usize) {
    let models = m.models();
    let kind = kind_of(p, models);
    let n = m.v[p];
    let res = res_of(p, models);
    let label = label_of(p, models, m.engine());
    let label = match label.split_once(' ') {
        Some((t, rest)) if p >= PANEL_A && (t == "A" || t == "B") => rest.to_string(),
        _ => label,
    };
    let label = label.replace("Seq ", "").replace("Arp ", "");
    let mut val = show_k(kind, n);
    if val.chars().count() > 6 {
        val = short_k(kind, n);
    }
    let lroom = (((r.w - 22) / 8) as usize).saturating_sub(val.chars().count()).max(4);
    let badge = (m.ui.items.get(m.ui.focus) == Some(&Hit::Knob(p))) as u8;
    b.slider(r, p, &fit(&label.to_uppercase(), lroom), &val, n, res, (n * (res - 1) as f32).round() as i32, badge);
}

fn row_of(b: &mut Build<Hit>, m: &Model, panel: usize, cols: usize, row: usize, top: i32, ps: &[usize]) {
    for (i, p) in ps.iter().enumerate() {
        sl(b, m, cell(panel, i % cols, cols, row + i / cols, top), *p);
    }
}

pub fn build(m: &Model) -> Vec<Wd<Hit>> {
    let mut b = Build::new();
    header(&mut b, m);
    models_panel(&mut b, m);
    layer_panel(&mut b, m, P_A, 0);
    layer_panel(&mut b, m, P_B, 1);
    arp_panel(&mut b, m);
    seq_panel(&mut b, m);
    drum_panel(&mut b, m, P_DR1, 0);
    drum_panel(&mut b, m, P_DR2, 1);
    fx_panel(&mut b, m, P_ECHO, C_ECHO, &[T_MIX, T_SYNC, T_TIME, T_FB, T_TONE, T_WOW, T_DRIVE, T_HEADS], 4);
    fx_panel(&mut b, m, P_SPACE, C_SPACE, &[M_TYPE, M_RATE, M_DEPTH, M_MIX, M_FB, R_MIX, R_SIZE, R_DAMP], 4);
    fx_panel(&mut b, m, P_MASTER, C_MASTER, &[P_SRC, P_DEPTH, P_REL, P_DIV, P_CURVE, F_SWEEP, F_RES, L_DRIVE, G_MASTER, V_IN], 5);
    scenes_panel(&mut b, m);
    b.ws
}

fn header(b: &mut Build<Hit>, m: &Model) {
    let running = m.sh.transport.running();
    b.fixed_btn(Rect::new(8, 0, 100, ROW), if running { "STOP" } else { "PLAY" }, Hit::Play, running, Tone::Accent);
    b.fixed_btn(Rect::new(112, 0, 48, ROW), "-", Hit::Tempo(-1), false, Tone::Plain);
    b.fixed(Rect::new(164, 0, 128, ROW), Kind::Custom { id: C_BPM, touch: false }, None);
    b.fixed_btn(Rect::new(296, 0, 48, ROW), "+", Hit::Tempo(1), false, Tone::Plain);
    b.fixed_btn(Rect::new(348, 0, 112, ROW), "PRESETS", Hit::Presets, false, Tone::Plain);
    let mm = m.models();
    let info = if m.v[G_LAYERS] > 0.0 { format!("A {} + B {}", MODELS[mm[0]].short, MODELS[mm[1]].short) } else { MODELS[mm[0]].name.to_string() };
    let text = if m.status.is_empty() { fit(&info, 22) } else { fit(m.status, 22) };
    b.fixed_text(Rect::new(472, 12, 322, 28), &text, if m.status.is_empty() { Tone::Accent } else { Tone::Plain }, false);
}

fn models_panel(b: &mut Build<Hit>, m: &Model) {
    let p = P_MODELS;
    let mm = m.models();
    for l in 0..2 {
        let live = l == 0 || m.v[G_LAYERS] > 0.0;
        let name = if live { MODELS[mm[l]].short } else { "OFF" };
        b.btn(cell(p, l, 4, 0, TOP), &format!("{} {}", if l == 0 { "A" } else { "B" }, name), Hit::Edit(l), m.ui.edit == l, Tone::Plain);
    }
    sl(b, m, cell(p, 2, 4, 0, TOP), G_LAYERS);
    sl(b, m, cell(p, 3, 4, 0, TOP), G_SPLIT);
    for i in 0..N_MODELS {
        let r = cell(p, i % 4, 4, 1 + i / 4, TOP);
        let a = mm[0] == i;
        let bb = mm[1] == i && m.v[G_LAYERS] > 0.0;
        let tag = match (a, bb) {
            (true, true) => "A B",
            (true, false) => "A",
            (false, true) => "B",
            _ => "",
        };
        b.push(r, Kind::Btn { label: MODELS[i].short.to_string(), right: tag.to_string(), on: mm[m.ui.edit] == i, tone: Tone::Plain, left: true }, Some(Hit::Model(i)));
    }
    row_of(b, m, p, 4, 4, TOP, &[G_LEVEL_A, G_LEVEL_B, G_PAN_A, G_PAN_B]);
    row_of(b, m, p, 4, 5, TOP, &[G_OCT, G_MASTER]);
    b.btn(cell(p, 2, 4, 5, TOP), "PANIC", Hit::Panic, false, Tone::Plain);
}

fn layer_panel(b: &mut Build<Hit>, m: &Model, panel_ix: usize, l: usize) {
    b.custom(span(panel_ix, 0, 5, 0, TOP, 5, 2), C_HERO + l, false);
    let n = MODELS[m.models()[l]].spec.len().min(NP);
    for s in 0..n {
        sl(b, m, cell(panel_ix, s % 5, 5, 2 + s / 5, TOP), panel(l, s));
    }
}

fn arp_panel(b: &mut Build<Hit>, m: &Model) {
    let p = P_ARP;
    b.custom(Rect::new(panel_x(p), ry(0), PANEL_W, ROW), C_KEYS, false);
    row_of(b, m, p, 4, 1, TOP, &[A_MODE, A_RATE, A_OCT, A_GATE, A_SWING, A_LATCH, G_OCT]);
    b.custom(Rect::new(panel_x(p), ry(3), PANEL_W, 3 * PITCH - 2), C_HIST, false);
}

fn step_text(m: &Model) -> String {
    let i = m.ui.sel.min(15);
    let s = unpack_step(m.v[PAT_NOTE + i], m.v[PAT_FLAG + i]);
    if !s.on {
        return format!("STEP {}  OFF", i + 1);
    }
    let mut t = format!("STEP {}  {}", i + 1, note_name(s.note));
    if s.accent {
        t.push_str("  ACCENT");
    }
    if s.slide {
        t.push_str("  SLIDE");
    }
    if s.tie {
        t.push_str("  TIE");
    }
    if s.ratchet > 1 {
        t.push_str(&format!("  X{}", s.ratchet));
    }
    t
}

fn seq_panel(b: &mut Build<Hit>, m: &Model) {
    let p = P_SEQ;
    let x = panel_x(p);
    row_of(b, m, p, 4, 0, TOP, &[S_ON, S_RATE, S_LEN, S_SWING, S_TARGET, S_TRANS, S_GATE]);
    b.text(cell(p, 3, 4, 1, TOP), "TAP A STEP", Tone::Quiet, false);
    b.custom(Rect::new(x, ry(2), PANEL_W, 2 * PITCH - 2), C_STEPS, true);
    let steps: Vec<Step> = (0..16).map(|i| unpack_step(m.v[PAT_NOTE + i], m.v[PAT_FLAG + i])).collect();
    let s = steps[m.ui.sel.min(15)];
    let ops: [(&str, StepOp, bool); 10] = [
        ("NOTE-", StepOp::NoteDn, false),
        ("NOTE+", StepOp::NoteUp, false),
        ("OCT-", StepOp::OctDn, false),
        ("OCT+", StepOp::OctUp, false),
        ("ON", StepOp::On, s.on),
        ("ACC", StepOp::Accent, s.accent),
        ("SLIDE", StepOp::Slide, s.slide),
        ("TIE", StepOp::Tie, s.tie),
        ("RATCH", StepOp::Ratchet, s.ratchet > 1),
        ("CLEAR", StepOp::Clear, false),
    ];
    for (i, (t, op, on)) in ops.iter().enumerate() {
        b.btn(Rect::new(x + i as i32 * 70, ry(4), 68, ROW), t, Hit::Op(*op), *on, Tone::Plain);
    }
    b.text(Rect::new(x, ry(5) + 8, PANEL_W, 32), &step_text(m), Tone::Plain, false);
}

fn drum_panel(b: &mut Build<Hit>, m: &Model, panel_ix: usize, half: usize) {
    b.custom(Rect::new(panel_x(panel_ix), ry(0), PANEL_W, 5 * PITCH - 2), C_LANES + half, true);
    let ps: [usize; 4] = if half == 0 { [S_ON, S_RATE, S_LEN, S_SWING] } else { [S_LEN, S_TARGET, S_TRANS, S_GATE] };
    row_of(b, m, panel_ix, 4, 5, TOP, &ps);
}

fn fx_panel(b: &mut Build<Hit>, m: &Model, panel_ix: usize, id: usize, ps: &[usize], cols: usize) {
    b.custom(span(panel_ix, 0, cols, 0, TOP, cols, 4), id, false);
    row_of(b, m, panel_ix, cols, 4, TOP, ps);
}

fn scenes_panel(b: &mut Build<Hit>, m: &Model) {
    let p = P_SCENES;
    let cur = pick_of(SCENES, m.v[SC_CUR]);
    for i in 0..SCENES {
        let r = span(p, i % 4, 4, (i / 4) * 2, TOP, 1, 2);
        let used = m.used[i];
        let morphing = matches!(m.morph, Some((to, _)) if to == i);
        let label = if used { format!("{}  {}", i + 1, fit(&m.names[i], 12)) } else { format!("{}  EMPTY", i + 1) };
        let right = if cur == i {
            "NOW"
        } else if morphing {
            "..."
        } else {
            ""
        };
        b.push(r, Kind::Btn { label, right: right.to_string(), on: cur == i && used, tone: if used { Tone::Plain } else { Tone::Quiet }, left: true }, Some(Hit::Scene(i)));
    }
    b.btn(cell(p, 0, 4, 4, TOP), if m.armed { "TAP A SCENE" } else { "STORE" }, Hit::Store, m.armed, Tone::Accent);
    sl(b, m, span(p, 1, 4, 4, TOP, 2, 1), SC_MORPH);
    b.text(Rect::new(panel_x(p), ry(5) + 8, PANEL_W, 32), "TAP A SCENE TO RECALL IT. STORE KEEPS EVERYTHING.", Tone::Quiet, false);
}

/// The controls the D-pad walks on a panel.
pub fn focus_items(ws: &[Wd<Hit>], panel_ix: usize) -> Vec<Hit> {
    let mut v = Vec::new();
    for w in ws.iter().filter(|w| !w.fixed && ((w.r.x + MARGIN) / (PANEL_W + GAP)) as usize == panel_ix) {
        match (&w.kind, w.act) {
            (Kind::Slider { id, .. }, _) => v.push(Hit::Knob(*id)),
            (Kind::Custom { id, .. }, _) if *id == C_STEPS => v.extend((0..16).map(Hit::Step)),
            (_, Some(h @ (Hit::Edit(_) | Hit::Model(_) | Hit::Op(_) | Hit::Scene(_) | Hit::Store))) => v.push(h),
            _ => {}
        }
    }
    v
}

/// The hit a finger puts down inside a custom widget, from its position inside the widget (0..1).
pub fn touch_hit(id: usize, fx: f32, fy: f32) -> Option<Hit> {
    match id {
        C_STEPS => Some(Hit::Step(((fx * 16.0) as usize).min(15))),
        C_LANES | 17 => {
            let half = id - C_LANES;
            let row = ((fy * 5.0) as usize).min(4);
            let px = fx * PANEL_W as f32;
            if px < LABEL_W as f32 {
                return None;
            }
            let s = (((px - LABEL_W as f32) / ((PANEL_W - LABEL_W) as f32 / 16.0)) as usize).min(15);
            Some(if row == 4 { Hit::AccCell(s) } else { Hit::Lane(half * 4 + row, s) })
        }
        _ => None,
    }
}

// ------------------------------------------------------------------------------------------------ the pictures

/// What the painters read beside the app's shared state.
pub struct Paint<'a> {
    pub sh: &'a Shared,
    pub ui: &'a Ui,
    pub v: &'a [f32],
    pub secs: f32,
    pub bpm: f32,
}

fn tile(c: &mut Canvas, r: Rect) {
    ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
}

pub fn paint_custom(c: &mut Canvas, r: Rect, id: usize, p: &Paint) {
    match id {
        C_BPM => bpm(c, r, p),
        C_HERO | 11 => hero(c, r, id - C_HERO, p),
        C_KEYS => keys(c, r, p),
        C_HIST => hist(c, r, p),
        C_STEPS => steps(c, r, p),
        C_LANES | 17 => lanes(c, r, id - C_LANES, p),
        C_ECHO => echo(c, r, p),
        C_SPACE => space(c, r, p),
        C_MASTER => master(c, r, p),
        _ => {}
    }
}

fn bpm(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    draw_text(c, &format!("{:.1}", p.bpm), r.x + r.w / 2 - 10, r.y + 31, Face::C24, INK, 0, 0.0);
    draw_text(c, "BPM", r.x + r.w - 6, r.y + 31, Face::S14, DIM, 1, 0.0);
    if p.sh.transport.running() && p.sh.step.load(Relaxed) % 4 == 0 {
        c.circle((r.x + 12) as f32, (r.y + 12) as f32, 4.0, accent());
    }
}

fn scope(c: &mut Canvas, p: &Paint, x: i32, y: i32, w: i32, h: i32, col: u32) {
    let (mut px, mut py) = (0.0f32, 0.0f32);
    let n = 128;
    for i in 0..n {
        let s = p.sh.scope_at(i * 2).clamp(-1.0, 1.0);
        let xx = x as f32 + i as f32 / (n - 1) as f32 * w as f32;
        let yy = y as f32 + h as f32 / 2.0 - s * h as f32 * 0.46;
        if i > 0 {
            c.line(px, py, xx, yy, 2.0, col);
        }
        px = xx;
        py = yy;
    }
}

fn hero(c: &mut Canvas, r: Rect, l: usize, p: &Paint) {
    tile(c, r);
    let models = [pick_of(N_MODELS, p.v[G_MODEL_A]), pick_of(N_MODELS, p.v[G_MODEL_B])];
    let live = l == 0 || p.v[G_LAYERS] > 0.0;
    let info = &MODELS[models[l]];
    let (x, y, w, h) = (r.x + 10, r.y + 26, r.w - 20, r.h - 34);
    draw_text(c, &format!("{} {}", if l == 0 { "A" } else { "B" }, info.name), r.x + 12, r.y + 19, Face::S14, INK, -1, 0.0);
    let tag = if live { info.tag } else { "LAYER OFF: SET LAYERS TO STACK OR SPLIT" };
    draw_text(c, &fit(tag, 46), r.x + r.w - 12, r.y + 19, Face::R14, DIM, 1, 0.0);
    match info.hero {
        Hero::Curve | Hero::Scope | Hero::Motion => {
            if info.hero == Hero::Curve {
                let fc = p.sh.cut[l].get().clamp(30.0, 18000.0);
                let q = p.v[panel(l, info.reso)];
                let mut prev: Option<f32> = None;
                for i in 0..w {
                    let fr = 20.0 * 1000.0f32.powf(i as f32 / w as f32);
                    let rr = fr / fc;
                    let peak = 1.0 + q * 6.0 * (-(rr.ln()).powi(2) * 18.0).exp();
                    let mag = peak / (1.0 + rr.powi(4)).sqrt();
                    let yy = ((y + h) as f32 - (mag.max(0.001).log10() * 20.0 + 30.0) / 42.0 * h as f32).clamp(y as f32, (y + h) as f32);
                    c.rect_a(x + i, yy as i32, 1, y + h - yy as i32, accent(), 0.16);
                    if let Some(pv) = prev {
                        c.line((x + i - 1) as f32, pv, (x + i) as f32, yy, 2.0, accent());
                    }
                    prev = Some(yy);
                }
            }
            scope(c, p, x, y, w, h, if info.hero == Hero::Curve { INK } else { accent() });
            if info.hero == Hero::Motion {
                let a = p.sh.aux[l].get().clamp(0.0, 1.0);
                c.circle_a(x as f32 + a * w as f32, (y + h / 2) as f32, 10.0, accent(), 0.5);
                c.circle(x as f32 + a * w as f32, (y + h / 2) as f32, 4.0, INK);
            }
        }
        Hero::Keys => {
            let kw = w / 36;
            for i in 0..36 {
                let n = 48 + i;
                if matches!(n % 12, 1 | 3 | 6 | 8 | 10) {
                    continue;
                }
                let held = p.sh.key_vel[n as usize].load(Relaxed) > 0;
                c.rrect(x + i * kw, y, kw - 1, h, 3.0, if held { accent() } else { mix(INK, TILE, 0.15) });
            }
            for i in 0..36 {
                let n = 48 + i;
                if matches!(n % 12, 1 | 3 | 6 | 8 | 10) {
                    let held = p.sh.key_vel[n as usize].load(Relaxed) > 0;
                    c.rrect(x + i * kw + 2, y, kw - 3, h / 2, 3.0, if held { mix(accent(), WHITE, 0.4) } else { BG });
                }
            }
        }
        Hero::Formant => {
            let a = p.sh.aux[l].get().clamp(0.0, 1.0);
            for i in 0..40 {
                let fr = i as f32 / 39.0;
                let g = (-((fr - 0.18 - a * 0.1) * 9.0).powi(2)).exp() + 0.8 * (-((fr - 0.5 - a * 0.2) * 8.0).powi(2)).exp() + 0.5 * (-((fr - 0.8) * 9.0).powi(2)).exp();
                let bh = (g.min(1.2) * h as f32 * 0.8).max(3.0) as i32;
                c.rrect_a(x + i * w / 40 + 1, y + h - bh, w / 40 - 3, bh, 3.0, mix(accent(), WHITE, fr * 0.5), 0.9);
            }
            scope(c, p, x, y, w, h, INK);
        }
        Hero::Engine => {
            let e = engine_of(p.v, models)[l];
            for (i, n) in ["FM", "STRING", "DRUM", "SAMPLE"].iter().enumerate() {
                let xx = x + i as i32 * w / 4;
                c.rrect_a(xx + 2, y, w / 4 - 6, 26, 6.0, if i == e { accent() } else { TILE }, 0.95);
                draw_text(c, n, xx + w / 8, y + 19, Face::S14, if i == e { WHITE } else { DIM }, 0, 0.0);
            }
            scope(c, p, x, y + 30, w, h - 30, INK);
        }
        Hero::Drums => {
            let k = p.sh.aux[l].get().clamp(0.0, 1.0);
            for i in 0..LANES {
                let cx = x as f32 + (i as f32 + 0.5) * w as f32 / 8.0;
                let cy = (y + h / 2 - 6) as f32;
                let rr = 20.0 + if i == 0 { k * 8.0 } else { 0.0 };
                c.circle_a(cx, cy, rr + 6.0, accent(), 0.15 + if i == 0 { k * 0.4 } else { 0.0 });
                c.ring(cx, cy, rr, 3.0, accent());
                draw_text(c, LANE_NAMES[i], cx as i32, y + h - 2, Face::R14, DIM, 0, 0.0);
            }
            scope(c, p, x, y, w, h - 18, INK);
        }
    }
}

fn is_black(n: i32) -> bool {
    matches!(n % 12, 1 | 3 | 6 | 8 | 10)
}

fn keys(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let an = p.sh.arp_note.load(Relaxed) as i32;
    let kw = (r.w - 16) as f32 / 25.0;
    for pass in 0..2 {
        for i in 0..25 {
            let n = 48 + i;
            if is_black(n) != (pass == 1) {
                continue;
            }
            let x = (r.x + 8) as f32 + i as f32 * kw;
            let held = p.sh.key_vel[n as usize].load(Relaxed) > 0;
            let sound = an == n && p.v[A_MODE] > 0.0;
            let col = if sound { mix(accent(), WHITE, 0.5) } else if held { accent() } else if pass == 1 { BG } else { mix(INK, TILE, 0.2) };
            c.rrect(x as i32 + 1, r.y + 6, kw as i32 - 1 - pass, if pass == 1 { r.h / 2 - 4 } else { r.h - 12 }, 3.0, col);
        }
    }
}

fn hist(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let h = p.ui.history();
    let (lo, hi) = h.iter().fold((127u8, 0u8), |a, n| (a.0.min(*n), a.1.max(*n)));
    let span = (hi.saturating_sub(lo)).max(12) as f32;
    for g in 0..5 {
        c.rect_a(r.x + 8, r.y + 12 + g * 28, r.w - 16, 1, WHITE, 0.08);
    }
    let n = h.len();
    let xs = |i: usize| r.x as f32 + 20.0 + i as f32 * ((r.w - 40) as f32 / 48.0);
    let ys = |note: u8| (r.y + r.h - 16) as f32 - (note as f32 - lo as f32) / span * (r.h - 36) as f32;
    for (i, note) in h.iter().enumerate() {
        let age = 1.0 - (n - 1 - i) as f32 / 48.0;
        let col = mix(TILE, if i + 1 == n { WHITE } else { accent() }, age);
        if i > 0 {
            c.line(xs(i - 1), ys(h[i - 1]), xs(i), ys(*note), 1.5, mix(TILE, accent(), age));
        }
        c.circle(xs(i), ys(*note), 2.5 + age * 2.0, col);
    }
    if p.v[A_MODE] == 0.0 {
        draw_text(c, "ARP OFF: PICK A MODE, THEN HOLD KEYS", r.x + r.w / 2, r.y + r.h / 2 + 4, Face::M14, DIM, 0, 0.0);
    }
}

fn steps(c: &mut Canvas, r: Rect, p: &Paint) {
    let len = real(S_LEN, p.v[S_LEN]) as usize;
    let cur = p.sh.step.load(Relaxed);
    let running = p.v[S_ON] > 0.5 && p.sh.transport.running();
    let cw = r.w / 16;
    for i in 0..16usize {
        let s = unpack_step(p.v[PAT_NOTE + i], p.v[PAT_FLAG + i]);
        let x = r.x + i as i32 * cw;
        let live = i < len;
        let col = if !live { BG } else if s.on { mix(TILE, accent(), 0.5) } else { TILE };
        c.rrect(x, r.y, cw - 3, r.h, 5.0, col);
        if running && cur == i as i32 {
            c.rrect_a(x, r.y, cw - 3, r.h, 5.0, WHITE, 0.22);
        }
        let ink = if s.on && live { INK } else { DIM };
        draw_text(c, &format!("{}", i + 1), x + (cw - 3) / 2, r.y + 17, Face::S14, ink, 0, 0.0);
        if s.on {
            draw_text(c, &note_name(s.note), x + (cw - 3) / 2, r.y + 43, Face::S14, ink, 0, 0.0);
        }
        for (k, (t, on)) in [("A", s.accent), ("S", s.slide), ("T", s.tie)].iter().enumerate() {
            draw_text(c, t, x + 9 + k as i32 * 13, r.y + 66, Face::R14, if *on { WHITE } else { mix(TILE, BG, 0.5) }, 0, 0.0);
        }
        if s.ratchet > 1 {
            draw_text(c, &format!("x{}", s.ratchet), x + (cw - 3) / 2, r.y + 90, Face::R14, ink, 0, 0.0);
        }
        if p.ui.sel == i {
            c.rrect_line(x, r.y, cw - 3, r.h, 5.0, 2.0, INK);
        }
    }
}

fn lanes(c: &mut Canvas, r: Rect, half: usize, p: &Paint) {
    tile(c, r);
    let models = [pick_of(N_MODELS, p.v[G_MODEL_A]), pick_of(N_MODELS, p.v[G_MODEL_B])];
    let snap = models[0] == 10 || (p.v[G_LAYERS] > 0.0 && models[1] == 10);
    let names = if snap { LANE_NAMES_SNAP } else { LANE_NAMES };
    let len = real(S_LEN, p.v[S_LEN]) as usize;
    let cur = p.sh.step.load(Relaxed);
    let running = p.v[S_ON] > 0.5 && p.sh.transport.running();
    let acc = real_k(PKind::Bits(65535), p.v[DR_ACC]) as u32;
    let rh = r.h / 5;
    let cw = (r.w - LABEL_W) as f32 / 16.0;
    for row in 0..5usize {
        let y = r.y + row as i32 * rh;
        let (mask, lane) = if row < 4 {
            let lane = half * 4 + row;
            (real_k(PKind::Bits(65535), p.v[DR_LANE + lane]) as u32, lane)
        } else {
            (acc, 0)
        };
        let name = if row < 4 { names[lane] } else { "ACCENT" };
        draw_text(c, name, r.x + 6, y + rh / 2 + 5, Face::S14, if row < 4 { DIM } else { accent() }, -1, 0.0);
        for s in 0..16usize {
            let x = r.x + LABEL_W + (s as f32 * cw) as i32;
            let on = mask >> s & 1 != 0;
            let bg = if s / 4 % 2 == 0 { mix(TILE, WHITE, 0.07) } else { mix(TILE, BG, 0.35) };
            let col = if on {
                if row == 4 {
                    mix(accent(), WHITE, 0.4)
                } else {
                    accent()
                }
            } else {
                bg
            };
            let w = cw as i32 - 2;
            c.rrect(x, y + 2, w, rh - 4, 4.0, if s < len { col } else { mix(col, BG, 0.6) });
            if running && cur == s as i32 {
                c.rrect_a(x, y + 2, w, rh - 4, 4.0, WHITE, 0.22);
            }
        }
    }
}

fn echo(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let ang = p.sh.reel.get();
    let lvl = p.sh.echo_level.get().clamp(0.0, 1.0);
    let fb = real(T_FB, p.v[T_FB]);
    let wow = p.v[T_WOW];
    let mixv = p.v[T_MIX];
    let (lx, rx, cy) = ((r.x + r.w / 4) as f32, (r.x + r.w * 3 / 4) as f32, (r.y + 62) as f32);
    for (k, cx) in [lx, rx].iter().enumerate() {
        let pack = 44.0 - k as f32 * 6.0 + if k == 0 { 4.0 } else { 0.0 };
        c.circle_a(*cx, cy, pack + 8.0, accent(), 0.08 + lvl * 0.4);
        c.circle(*cx, cy, pack, BG);
        c.ring(*cx, cy, pack, 2.0, DIM);
        c.circle(*cx, cy, 18.0, TILE);
        for s in 0..3 {
            let a = ang + s as f32 * std::f32::consts::TAU / 3.0;
            c.line(*cx, cy, cx + a.cos() * 16.0, cy + a.sin() * 16.0, 4.0, INK);
        }
        c.circle(*cx, cy, 5.0, BG);
    }
    let hy = cy + 82.0;
    let wob = |t: f32| (p.secs * 9.0 + t * 7.0).sin() * wow * 6.0;
    let pts = [(lx - 38.0, cy + 6.0), (lx - 30.0, hy - 22.0 + wob(0.0)), (lx + 20.0, hy + wob(0.2)), (rx - 20.0, hy + wob(0.8)), (rx + 30.0, hy - 22.0 + wob(1.0)), (rx + 38.0, cy + 6.0)];
    for i in 0..pts.len() - 1 {
        c.line(pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, 4.0, mix(DIM, accent(), (lvl * 0.6 + fb * 0.3).min(1.0)));
    }
    let heads = [1u32, 2, 4, 3, 5, 6, 7][pick_of(7, p.v[T_HEADS])];
    for hd in 0..3 {
        let hx = lx + 60.0 + hd as f32 * ((rx - lx - 120.0) / 2.0);
        let on = heads >> hd & 1 != 0;
        c.rrect((hx - 14.0) as i32, (hy - 22.0 + wob(0.5)) as i32, 28, 22, 5.0, if on { mix(accent(), WHITE, lvl) } else { BG });
        draw_text(c, &format!("{}", hd + 1), hx as i32, (hy - 5.0) as i32, Face::S14, if on { WHITE } else { DIM }, 0, 0.0);
    }
    draw_text(c, "TAPE ECHO", r.x + 12, r.y + 19, Face::S14, INK, -1, 0.0);
    let (tw, tx) = (r.w - 40, r.x + 20);
    c.rrect(tx, r.y + r.h - 22, tw, 10, 5.0, BG);
    c.rrect(tx, r.y + r.h - 22, (tw as f32 * (mixv * 0.7 + lvl * 0.3).min(1.0)) as i32, 10, 5.0, mix(accent(), WHITE, fb * 0.5));
}

fn space(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let t = p.secs;
    let kind = pick_of(4, p.v[M_TYPE]);
    let depth = p.v[M_DEPTH];
    let rate = real(M_RATE, p.v[M_RATE]);
    let half = r.w / 2;
    let mut prev = (0.0f32, 0.0f32);
    for i in 0..=(half - 30) / 3 {
        let u = i as f32 / ((half - 30) / 3) as f32;
        let xx = (r.x + 16) as f32 + u * (half - 30) as f32;
        let yy = (r.y + r.h / 2) as f32 + ((u * 4.0 + t * rate).sin() * depth * 50.0) * if kind == 0 { 0.0 } else { 1.0 };
        if i > 0 {
            c.line(prev.0, prev.1, xx, yy, 3.0, accent());
        }
        prev = (xx, yy);
    }
    draw_text(c, ["MODULATION OFF", "CHORUS", "FLANGER", "PHASER"][kind], r.x + 16, r.y + 19, Face::S14, INK, -1, 0.0);
    let size = p.v[R_SIZE];
    let mixv = p.v[R_MIX];
    for k in 0..6 {
        let rr = 14.0 + k as f32 * (8.0 + size * 14.0) + (t * 0.6 + k as f32 * 0.5).sin() * 2.0;
        c.ring((r.x + half + half / 2) as f32, (r.y + r.h / 2 + 6) as f32, rr.min(r.h as f32 / 2.0 - 6.0), 2.0, mix(TILE, accent(), mixv * (1.0 - k as f32 / 7.0) + 0.1));
    }
    draw_text(c, "ROOM", r.x + half + 16, r.y + 19, Face::S14, INK, -1, 0.0);
}

fn master(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let half = r.w / 2;
    let depth = real(P_DEPTH, p.v[P_DEPTH]);
    let rel = real(P_REL, p.v[P_REL]);
    let curve = real(P_CURVE, p.v[P_CURVE]);
    let w = half - 30;
    let mut prev: Option<f32> = None;
    for i in 0..w {
        let u = i as f32 / w as f32;
        let e = (1.0 - u * (0.35 / rel.max(0.05)).min(8.0)).clamp(0.0, 1.0).powf(1.0 + curve * 2.0);
        let yy = (r.y + 130) as f32 - (1.0 - depth * e) * 80.0;
        if let Some(pv) = prev {
            c.line((r.x + 16 + i) as f32 - 1.0, pv, (r.x + 16 + i) as f32, yy, 3.0, accent());
        }
        prev = Some(yy);
    }
    draw_text(c, "PUMP CURVE", r.x + 16, r.y + 19, Face::S14, INK, -1, 0.0);
    let duck = p.sh.duck.get().clamp(0.0, 1.0);
    c.rrect(r.x + 16, r.y + r.h - 28, w, 10, 5.0, BG);
    c.rrect(r.x + 16, r.y + r.h - 28, (w as f32 * duck) as i32, 10, 5.0, accent());
    let sw = real(F_SWEEP, p.v[F_SWEEP]);
    let mut prev: Option<f32> = None;
    for i in 0..w {
        let u = i as f32 / w as f32;
        let fc = 0.5 + sw * 0.5;
        let g = if sw < 0.0 { 1.0 / (1.0 + ((0.2 - sw * 0.2) / u.max(0.01)).powi(4)) } else { 1.0 / (1.0 + (u.max(0.01) / fc.max(0.05)).powi(4)) };
        let yy = (r.y + 130) as f32 - g * 80.0;
        let x = (r.x + half + 16 + i) as f32;
        if let Some(pv) = prev {
            c.line(x - 1.0, pv, x, yy, 3.0, INK);
        }
        prev = Some(yy);
    }
    draw_text(c, "MASTER SWEEP", r.x + half + 16, r.y + 19, Face::S14, INK, -1, 0.0);
    let red = p.sh.lim_red.get().clamp(0.0, 1.0);
    draw_text(c, &format!("LIMITER {:.0}%", red * 100.0), r.x + half + 16, r.y + r.h - 18, Face::S14, if red > 0.05 { accent() } else { DIM }, -1, 0.0);
}
