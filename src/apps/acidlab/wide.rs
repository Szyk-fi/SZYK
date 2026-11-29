//! ACID LAB on the wide canvas: eleven panels of 704 px. BASS 1 and BASS 2 each get a pattern panel (the piano roll,
//! the step editor and the pattern tools) and a sound panel (the live filter and all fifteen controls); DRUMS is two
//! panels of six voices each (the step grid, the step editor, the tools), VOICES holds the 36 drum voice controls,
//! MIX has the four strips, FX the delay, drive, compressor and limiter, SONG the timeline and the section table.
//! Every control of the app is on a slider or a button of 48 px or more, a finger held still on a slider drops into
//! fine adjust (`ui_kit::fine`), and what is drawn and what answers a touch come from the one list `build` returns, so
//! they cannot drift apart. The buttons carry the app's own `Hit`, so the touch logic is the classic picture's.
//! The old 800 x 480 picture (`ui.rs`) is kept behind the "Layout" setting (Classic).

use super::drums::{KIT_NAMES, NV, VOICE_NAMES, VOICE_SHORT};
use super::engine::*;
use super::params::*;
use super::pattern::{note_name, pat_name, Kind, MAX_STEPS, N_BANK, N_SLOT, PAGE};
use super::ui::{short_label, Act as Focus, Hit, Op, Ui, View, VOICE_COL};
use super::widgets::*;
use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::wide_kit::Kind as Kind2;
use crate::ui_kit::wide_kit::*;
use crate::ui_kit::{self, text as draw_text, Face};
use std::sync::atomic::Ordering::Relaxed;

pub const P_B1: usize = 0;
pub const P_B1S: usize = 1;
pub const P_B2: usize = 2;
pub const P_B2S: usize = 3;
pub const P_DR1: usize = 4;
pub const P_DR2: usize = 5;
pub const P_VX1: usize = 6;
pub const P_VX2: usize = 7;
pub const P_MIX: usize = 8;
pub const P_FX: usize = 9;
pub const P_SONG: usize = 10;
pub const PANELS: [Panel; 11] = [
    Panel { name: "BASS 1", width: PANEL_W },
    Panel { name: "B1 SOUND", width: PANEL_W },
    Panel { name: "BASS 2", width: PANEL_W },
    Panel { name: "B2 SOUND", width: PANEL_W },
    Panel { name: "DRUMS", width: PANEL_W },
    Panel { name: "DRUMS 2", width: PANEL_W },
    Panel { name: "VOICES", width: PANEL_W },
    Panel { name: "VOICES 2", width: PANEL_W },
    Panel { name: "MIX", width: PANEL_W },
    Panel { name: "FX", width: PANEL_W },
    Panel { name: "SONG", width: PANEL_W },
];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: GAP, margin: MARGIN };

/// The classic view a panel belongs to (the hardware keys and knobs work on it).
pub fn view_of(panel: usize) -> View {
    match panel {
        P_B1 | P_B1S => View::Bass1,
        P_B2 | P_B2S => View::Bass2,
        P_DR1 | P_DR2 | P_VX1 | P_VX2 => View::Drums,
        P_MIX => View::Mix,
        P_FX => View::Fx,
        _ => View::Song,
    }
}

// the widgets the app paints itself
pub const C_TEMPO: usize = 1;
pub const C_ROLL: usize = 10;
pub const C_FILT: usize = 12;
pub const C_GRID: usize = 14;
pub const C_METER: usize = 20;
pub const C_GR: usize = 24;
pub const C_DLY: usize = 30;
pub const C_DRV: usize = 31;
pub const C_CMP: usize = 32;
pub const C_LIM: usize = 33;
pub const C_TL: usize = 40;

pub const TL_W: i32 = 556;
pub const SONG_ROWS: usize = 3;
const LABEL_W: i32 = 76;

/// What the picture shows of the app.
pub struct Model<'a> {
    pub sh: &'a Shared,
    pub ui: &'a Ui,
    pub routes: &'a [String; 3],
    pub can_undo: bool,
    pub has_clip: bool,
    pub status: &'a str,
}

/// How many positions a finger can pick on a control's slider: a stepped control's own count, 101 for a percentage, 128
/// for the rest. More positions than pixels is what turns fine adjust on.
pub fn res_of(p: usize) -> i32 {
    match defs()[p].kind {
        PKind::Pick(l) => l.len() as i32,
        PKind::Amt | PKind::Bi => 101,
        _ => 128,
    }
}

fn ry(row: i32) -> i32 {
    TOP + row * PITCH
}

fn sl(b: &mut Build<Hit>, m: &Model, r: Rect, p: usize, label: &str) {
    let n = m.sh.n(p);
    let res = res_of(p);
    let badge = matches!(m.ui.items.get(m.ui.focus), Some(Focus::Param(q)) if *q == p) as u8;
    b.slider(r, p, label, &show(p, n), n, res, (n * (res - 1) as f32).round() as i32, badge);
}

fn lab(p: usize) -> String {
    short_label(p).to_uppercase()
}

pub fn build(m: &Model) -> Vec<Wd<Hit>> {
    let mut b = Build::new();
    header(&mut b, m);
    for (part, seq, snd) in [(0usize, P_B1, P_B1S), (1, P_B2, P_B2S)] {
        bass_seq(&mut b, m, part, seq);
        bass_sound(&mut b, m, part, snd);
    }
    drum_seq(&mut b, m, P_DR1, 0);
    drum_seq(&mut b, m, P_DR2, 1);
    voices(&mut b, m, P_VX1, 0);
    voices(&mut b, m, P_VX2, 1);
    mixer(&mut b, m);
    fx(&mut b, m);
    song(&mut b, m);
    b.ws
}

fn header(b: &mut Build<Hit>, m: &Model) {
    let sh = m.sh;
    let playing = sh.clock.running();
    b.fixed_btn(Rect::new(8, 0, 100, ROW), if playing { "STOP" } else { "PLAY" }, Hit::Play, playing, Tone::Accent);
    b.fixed_btn(Rect::new(112, 0, 48, ROW), "-", Hit::TempoStep(-1), false, Tone::Plain);
    b.fixed(Rect::new(164, 0, 128, ROW), Kind2::Custom { id: C_TEMPO, touch: true }, None);
    b.fixed_btn(Rect::new(296, 0, 48, ROW), "+", Hit::TempoStep(1), false, Tone::Plain);
    b.fixed_btn(Rect::new(348, 0, 100, ROW), if sh.is_song() { "SONG" } else { "PATTERN" }, Hit::Mode, sh.is_song(), Tone::Plain);
    b.fixed_btn(Rect::new(452, 0, 112, ROW), "PRESETS", Hit::Presets, false, Tone::Plain);
    b.fixed_text(Rect::new(574, 12, 220, 28), if m.status.is_empty() { "ACID LAB" } else { m.status }, if m.status.is_empty() { Tone::Accent } else { Tone::Plain }, false);
}

/// The pattern chooser: a bank key that steps on, the eight patterns of the bank.
fn pat_row(b: &mut Build<Hit>, m: &Model, part: usize, panel: usize) {
    let x = panel_x(panel);
    let cur = m.sh.cur_pat(part);
    b.btn(Rect::new(x, ry(0), 100, ROW), &format!("BANK {}", (b'A' + (cur / N_SLOT) as u8) as char), Hit::Bank((cur / N_SLOT + 1) % N_BANK), false, Tone::Plain);
    for i in 0..N_SLOT {
        let pi = (cur / N_SLOT) * N_SLOT + i;
        let on = cur % N_SLOT == i;
        let used = !m.sh.pats.is_empty(part, pi);
        b.btn(Rect::new(x + 104 + i as i32 * 75, ry(0), 71, ROW), &(i + 1).to_string(), Hit::Slot(i), on, if used || on { Tone::Plain } else { Tone::Quiet });
    }
}

fn tool_row(b: &mut Build<Hit>, m: &Model, panel: usize, row: i32) {
    let x = panel_x(panel);
    let list = [
        ("COPY", Op::Copy),
        (if m.has_clip { "PASTE" } else { "PASTE -" }, Op::Paste),
        ("CLEAR", Op::Clear),
        ("SHIFT <", Op::ShiftLeft),
        ("SHIFT >", Op::ShiftRight),
        ("RANDOM", Op::Random),
        ("MUTATE", Op::Mutate),
        (if m.can_undo { "UNDO" } else { "UNDO -" }, Op::Undo),
    ];
    for (i, (t, op)) in list.iter().enumerate() {
        b.btn(Rect::new(x + i as i32 * 88, ry(row), 84, ROW), t, Hit::Op(*op), false, Tone::Plain);
    }
}

fn bass_seq(b: &mut Build<Hit>, m: &Model, part: usize, panel: usize) {
    let x = panel_x(panel);
    let sh = m.sh;
    pat_row(b, m, part, panel);
    b.custom(Rect::new(x, ry(1), PANEL_W, 2 * PITCH - 2), C_ROLL + part, true);
    let cur = sh.cur_pat(part);
    let len = sh.pats.len(part, cur);
    let sel = m.ui.cursor[part].min(len.saturating_sub(1)).min(MAX_STEPS - 1);
    let st = sh.pats.bass(part, cur, sel);
    let ops = [("NOTE -", Op::NoteDown), ("NOTE +", Op::NoteUp), ("OCT -", Op::OctDown), ("OCT +", Op::OctUp), ("ACCENT", Op::Accent), ("SLIDE", Op::Slide), ("TIE", Op::Tie), ("REST", Op::Rest)];
    for (i, (t, op)) in ops.iter().enumerate() {
        let on = match op {
            Op::Accent => st.kind == Kind::Note && st.accent,
            Op::Slide => st.kind == Kind::Note && st.slide,
            Op::Tie => st.kind == Kind::Tie,
            Op::Rest => st.kind == Kind::Rest,
            _ => false,
        };
        b.btn(Rect::new(x + i as i32 * 88, ry(3), 84, ROW), t, Hit::Op(*op), on, Tone::Plain);
    }
    tool_row(b, m, panel, 4);
    let n = len;
    let r5 = [
        ("LEN -", Op::LenDown, false),
        ("LEN +", Op::LenUp, false),
        (if n > 16 { if m.ui.page == 0 { "PAGE 1/2" } else { "PAGE 2/2" } } else { "PAGE 1/1" }, Op::Page, n > 16),
        ("XPOSE -", Op::XposeDown, false),
        ("XPOSE +", Op::XposeUp, false),
        ("REC", Op::Rec, m.ui.rec),
    ];
    for (i, (t, op, on)) in r5.iter().enumerate() {
        b.btn(Rect::new(x + i as i32 * 88, ry(5), 84, ROW), t, Hit::Op(*op), *on, Tone::Plain);
    }
    let w = bass_p(part, B_WAVE);
    b.btn(Rect::new(x + 528, ry(5), 84, ROW), ["SAW", "SQUARE"][sh.pick(w).min(1)], Hit::Toggle(w), false, Tone::Plain);
    b.text(Rect::new(x + 616, ry(5) + 4, 88, 40), &format!("LEN {}  XP {:+}", len, sh.pats.xpose(part, cur)), Tone::Quiet, false);
}

fn bass_sound(b: &mut Build<Hit>, m: &Model, part: usize, panel: usize) {
    b.custom(span(panel, 0, 4, 0, TOP, 2, 2), C_FILT + part, false);
    let order = [B_CUT, B_RES, B_ENV, B_DEC, B_ACC, B_DIST, B_TUNE, B_SLIDE, B_WAVE, B_LEVEL, B_PAN, B_SEND1, B_SEND2, B_MUTE, B_SOLO];
    let cells = [(0usize, 2usize), (0, 3), (1, 2), (1, 3)];
    for (i, off) in order.iter().enumerate() {
        let (row, col) = if i < 4 { cells[i] } else { (2 + (i - 4) / 4, (i - 4) % 4) };
        sl(b, m, cell(panel, col, 4, row, TOP), bass_p(part, *off), &lab(bass_p(part, *off)));
    }
}

fn drum_seq(b: &mut Build<Hit>, m: &Model, panel: usize, half: usize) {
    let x = panel_x(panel);
    let sh = m.sh;
    pat_row(b, m, 2, panel);
    b.custom(Rect::new(x, ry(1), PANEL_W, 3 * PITCH - 2), C_GRID + half, true);
    let cur = sh.cur_pat(2);
    let len = sh.pats.len(2, cur);
    let sel = m.ui.cursor[2].min(len.saturating_sub(1));
    let hit = sh.pats.hit(cur, sel, m.ui.voice);
    let ed = [("STEP", Op::StepOn, hit.on), ("ACCENT", Op::Accent, hit.on && hit.accent), ("FLAM", Op::Flam, hit.on && hit.flam), ("HEAR", Op::Audition, false), ("VOICE -", Op::VoiceDown, false), ("VOICE +", Op::VoiceUp, false)];
    for (i, (t, op, on)) in ed.iter().enumerate() {
        b.btn(Rect::new(x + i as i32 * 88, ry(4), 84, ROW), t, Hit::Op(*op), *on, Tone::Plain);
    }
    b.text(Rect::new(x + 536, ry(4) + 4, 168, 40), &format!("{}  STEP {}/{}", VOICE_NAMES[m.ui.voice], sel + 1, len), Tone::Quiet, false);
    if half == 0 {
        tool_row(b, m, panel, 5);
    } else {
        let n = len;
        let r5 = [
            ("LEN -", Op::LenDown, false),
            ("LEN +", Op::LenUp, false),
            (if n > 16 { if m.ui.page == 0 { "PAGE 1/2" } else { "PAGE 2/2" } } else { "PAGE 1/1" }, Op::Page, n > 16),
            ("REC", Op::Rec, m.ui.rec),
        ];
        for (i, (t, op, on)) in r5.iter().enumerate() {
            b.btn(Rect::new(x + i as i32 * 88, ry(5), 84, ROW), t, Hit::Op(*op), *on, Tone::Plain);
        }
        b.btn(Rect::new(x + 352, ry(5), 84, ROW), KIT_NAMES[sh.kit().min(1)], Hit::Toggle(G_KIT), false, Tone::Plain);
        sl(b, m, Rect::new(x + 440, ry(5), 264, ROW), G_DACC, "DRUM ACCENT");
    }
}

fn voices(b: &mut Build<Hit>, m: &Model, panel: usize, half: usize) {
    for r in 0..6usize {
        let v = half * 6 + r;
        let c0 = cell(panel, 0, 4, r, TOP);
        b.btn(c0, VOICE_NAMES[v], Hit::DrumVoice(v), m.ui.voice == v, Tone::Plain);
        for (k, (off, name)) in [(V_TUNE, "TUNE"), (V_DECAY, "DECAY"), (V_LEVEL, "LEVEL")].iter().enumerate() {
            sl(b, m, cell(panel, 1 + k, 4, r, TOP), voice_p(v, *off), &format!("{} {}", VOICE_SHORT[v], name));
        }
    }
}

fn mixer(b: &mut Build<Hit>, m: &Model) {
    let sh = m.sh;
    let top = TOP + 20;
    for col in 0..4usize {
        b.custom(Rect::new(cell(P_MIX, col, 4, 0, top).x, TOP + 4, 170, 12), C_METER + col, false);
    }
    let names = ["BASS 1", "BASS 2", "DRUMS"];
    for p in 0..3usize {
        let (lvl, s1, s2, mute, solo) = if p < 2 {
            (bass_p(p, B_LEVEL), bass_p(p, B_SEND1), bass_p(p, B_SEND2), bass_p(p, B_MUTE), bass_p(p, B_SOLO))
        } else {
            (D_LEVEL, D_SEND1, D_SEND2, D_MUTE, D_SOLO)
        };
        sl(b, m, cell(P_MIX, p, 4, 0, top), lvl, &format!("{} LEVEL", names[p]));
        if p < 2 {
            sl(b, m, cell(P_MIX, p, 4, 1, top), bass_p(p, B_PAN), "PAN");
        } else {
            sl(b, m, cell(P_MIX, p, 4, 1, top), G_KIT, "KIT");
        }
        sl(b, m, cell(P_MIX, p, 4, 2, top), s1, "SEND 1");
        sl(b, m, cell(P_MIX, p, 4, 3, top), s2, "SEND 2");
        let c4 = cell(P_MIX, p, 4, 4, top);
        b.btn(Rect::new(c4.x, c4.y, 83, ROW), "MUTE", Hit::Toggle(mute), sh.on(mute), Tone::Plain);
        b.btn(Rect::new(c4.x + 87, c4.y, 83, ROW), "SOLO", Hit::Toggle(solo), sh.on(solo), Tone::Plain);
        let lbl: String = m.routes[p].chars().take(14).collect();
        b.btn(cell(P_MIX, p, 4, 5, top), &format!("> {lbl}"), Hit::Route(p), false, Tone::Plain);
    }
    sl(b, m, cell(P_MIX, 3, 4, 0, top), G_MASTER, "MASTER");
    sl(b, m, cell(P_MIX, 3, 4, 1, top), G_GATE, "GATE LEN");
    sl(b, m, cell(P_MIX, 3, 4, 2, top), G_SWING, "SWING");
    b.custom(cell(P_MIX, 3, 4, 3, top), C_GR, false);
    b.text(cell(P_MIX, 3, 4, 4, top), &format!("{:.1} BPM", sh.tempo()), Tone::Accent, true);
}

fn fx(b: &mut Build<Hit>, m: &Model) {
    b.custom(span(P_FX, 0, 4, 0, TOP, 2, 2), C_DLY, false);
    b.custom(span(P_FX, 2, 4, 0, TOP, 1, 2), C_DRV, false);
    b.custom(span(P_FX, 3, 4, 0, TOP, 1, 2), C_CMP, false);
    let rows: [[usize; 4]; 3] = [
        [F_DLY_TIME, F_DLY_FB, F_DLY_TONE, F_DLY_WIDTH],
        [F_DLY_RET, F_DRV_AMT, F_DRV_TONE, F_DRV_RET],
        [F_CMP_THR, F_CMP_RATIO, F_CMP_SC, F_CMP_MAKEUP],
    ];
    for (r, row) in rows.iter().enumerate() {
        for (c, p) in row.iter().enumerate() {
            let pre = if *p <= F_DLY_RET { "DLY" } else if *p <= F_DRV_RET { "DRV" } else { "CMP" };
            sl(b, m, cell(P_FX, c, 4, 2 + r, TOP), *p, &format!("{pre} {}", lab(*p)));
        }
    }
    sl(b, m, cell(P_FX, 0, 4, 5, TOP), F_LIM_CEIL, "LIMIT CEIL");
    b.custom(span(P_FX, 1, 4, 5, TOP, 3, 1), C_LIM, false);
}

fn song(b: &mut Build<Hit>, m: &Model) {
    let sh = m.sh;
    let x = panel_x(P_SONG);
    let n = sh.song.len();
    b.custom(Rect::new(x, ry(0), TL_W, 2 * PITCH - 2), C_TL, true);
    b.btn(Rect::new(x + 560, ry(0), 70, ROW), "UP", Hit::Op(Op::ScrollUp), false, Tone::Plain);
    b.btn(Rect::new(x + 634, ry(0), 70, ROW), "DOWN", Hit::Op(Op::ScrollDown), false, Tone::Plain);
    b.btn(Rect::new(x + 560, ry(1), 70, ROW), "FIELD -", Hit::Op(Op::FieldDown), false, Tone::Plain);
    b.btn(Rect::new(x + 634, ry(1), 70, ROW), "FIELD +", Hit::Op(Op::FieldUp), false, Tone::Plain);
    if n == 0 {
        b.text(Rect::new(x, ry(2) + 8, PANEL_W, 28), "EMPTY SONG - PRESS ADD", Tone::Quiet, false);
    }
    let running = sh.clock.running();
    let playing = sh.sec.load(Relaxed);
    for row in 0..SONG_ROWS {
        let i = m.ui.song_scroll + row;
        if i >= n {
            break;
        }
        let s = sh.song.get(i);
        let y = ry(2 + row as i32);
        b.btn(Rect::new(x, y, 56, ROW), &format!("{}", i + 1), Hit::SongCell(i, 5), running && playing == i as u32, Tone::Plain);
        let vals = [pat_name(s.pats[0] as usize), pat_name(s.pats[1] as usize), pat_name(s.pats[2] as usize), format!("x{}", s.reps), if s.tempo == 0 { "-".to_string() } else { format!("{}", s.tempo) }];
        let heads = ["B1", "B2", "DR", "REPS", "TEMPO"];
        for (f, v) in vals.iter().enumerate() {
            let on = i == m.ui.song_row && f == m.ui.song_field.min(4);
            b.push(
                Rect::new(x + 60 + f as i32 * 129, y, 125, ROW),
                Kind2::Btn { label: format!("{} {}", heads[f], v), right: String::new(), on, tone: Tone::Plain, left: false },
                Some(Hit::SongCell(i, f)),
            );
        }
    }
    let (la, _lb) = sh.song.loop_range();
    let _ = la;
    let r5 = [
        ("ADD", Op::SongAdd, false),
        ("INSERT", Op::SongInsert, false),
        ("DELETE", Op::SongDelete, false),
        ("DUP", Op::SongDup, false),
        ("PLAY AT", Op::SongPlayFrom, false),
        ("LOOP", Op::SongLoop, sh.song.looping()),
        ("LOOP A", Op::SongLoopA, false),
        ("LOOP B", Op::SongLoopB, false),
    ];
    for (i, (t, op, on)) in r5.iter().enumerate() {
        b.btn(Rect::new(x + i as i32 * 88, ry(5), 84, ROW), t, Hit::Op(*op), *on, Tone::Plain);
    }
}

/// What the D-pad and the knobs can sit on, on one panel: the sliders in order, the step note on a pattern panel, the
/// section field on the song panel, the route buttons on the mixer.
pub fn focus_items(ws: &[Wd<Hit>], panel: usize) -> Vec<Focus> {
    let x0 = panel_x(panel);
    let mut v = Vec::new();
    if matches!(panel, P_B1 | P_B2) {
        v.push(Focus::Note);
    }
    if panel == P_SONG {
        v.push(Focus::SongField);
    }
    for w in ws.iter().filter(|w| !w.fixed && w.r.x >= x0 && w.r.x < x0 + PANEL_W) {
        match (&w.kind, w.act) {
            (Kind2::Slider { id, .. }, _) => {
                if !v.contains(&Focus::Param(*id)) {
                    v.push(Focus::Param(*id));
                }
            }
            (_, Some(Hit::Route(p))) => v.push(Focus::Route(p)),
            _ => {}
        }
    }
    v
}

/// What a finger on one of the app's own widgets means: the `Hit` the classic picture would have got.
pub fn touch_hit(m: &Model, id: usize, fx: f32, fy: f32) -> Option<Hit> {
    let sh = m.sh;
    match id {
        C_ROLL | 11 => {
            let part = id - C_ROLL;
            let len = sh.pats.len(part, sh.cur_pat(part));
            let s = m.ui.page * PAGE + ((fx * PAGE as f32) as usize).min(PAGE - 1);
            (s < len).then_some(Hit::Cell(s))
        }
        C_GRID | 15 => {
            let half = id - C_GRID;
            let row = ((fy * 6.0) as usize).min(5);
            let v = half * 6 + row;
            let px = fx * PANEL_W as f32;
            if px < LABEL_W as f32 {
                return Some(Hit::DrumVoice(v));
            }
            let len = sh.pats.len(2, sh.cur_pat(2));
            let col = (((px - LABEL_W as f32) / ((PANEL_W - LABEL_W) as f32 / PAGE as f32)) as usize).min(PAGE - 1);
            let s = m.ui.page * PAGE + col;
            (s < len).then_some(Hit::DrumCell(v, s))
        }
        C_TL => {
            let n = sh.song.len();
            let first = m.ui.song_scroll.min(n.saturating_sub(1));
            let steps: Vec<usize> = (first..n).map(|i| sh.song.section_steps(&sh.pats, i)).collect();
            let blocks = timeline_blocks(&steps, TL_W, 24);
            timeline_hit(&blocks, (fx * TL_W as f32) as i32).map(|k| Hit::SongCell(first + k, 5))
        }
        _ => None,
    }
}

// ------------------------------------------------------------------------------------------------ the pictures

/// What the painters read beside the app's shared state.
pub struct Paint<'a> {
    pub sh: &'a Shared,
    pub ui: &'a Ui,
    pub secs: f32,
}

fn tile(c: &mut Canvas, r: Rect) {
    ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
}

pub fn paint_custom(c: &mut Canvas, r: Rect, id: usize, p: &Paint) {
    match id {
        C_TEMPO => tempo(c, r, p),
        C_ROLL | 11 => roll(c, r, id - C_ROLL, p),
        C_FILT | 13 => filter(c, r, id - C_FILT, p),
        C_GRID | 15 => grid(c, r, id - C_GRID, p),
        C_METER..=23 => meter(c, r, id - C_METER, p),
        C_GR => gr_meter(c, r, p),
        C_DLY => delay(c, r, p),
        C_DRV => drive(c, r, p),
        C_CMP => comp(c, r, p),
        C_LIM => limiter(c, r, p),
        C_TL => timeline(c, r, p),
        _ => {}
    }
}

fn tempo(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let sh = p.sh;
    draw_text(c, &format!("{:.1}", sh.tempo()), r.x + r.w / 2 - 10, r.y + 31, Face::C24, INK, 0, 0.0);
    draw_text(c, "BPM", r.x + r.w - 6, r.y + 31, Face::S14, DIM, 1, 0.0);
    if sh.clock.running() && sh.phase.get() < 0.5 {
        c.circle((r.x + 12) as f32, (r.y + 12) as f32, 4.0, accent());
    }
}

fn roll(c: &mut Canvas, r: Rect, b: usize, p: &Paint) {
    tile(c, r);
    let sh = p.sh;
    let cur = sh.cur_pat(b);
    let len = sh.pats.len(b, cur);
    let cw = r.w / PAGE as i32;
    let head = sh.step[b].load(Relaxed);
    let here = sh.clock.running() && sh.play_pat[b].load(Relaxed) as usize == cur;
    let sel = p.ui.cursor[b].min(len.saturating_sub(1)).min(MAX_STEPS - 1);
    let notes: Vec<u8> = (0..len)
        .filter_map(|s| {
            let st = sh.pats.bass(b, cur, s);
            (st.kind == Kind::Note).then_some(st.note)
        })
        .collect();
    let (lo, span) = pitch_window(&notes);
    let (top, hh) = (r.y + 18, r.h - 38);
    let rowh = hh as f32 / span as f32;
    let bh = (rowh - 1.0).max(6.0) as i32;
    let y_of = |n: u8| top + hh - ((n as i32 - lo + 1) as f32 * rowh) as i32;
    let pitch_at = |s: usize| -> Option<u8> {
        (0..=s)
            .rev()
            .find_map(|i| {
                let q = sh.pats.bass(b, cur, i);
                match q.kind {
                    Kind::Note => Some(Some(q.note)),
                    Kind::Tie => None,
                    Kind::Rest => Some(None),
                }
            })
            .flatten()
    };
    for col in 0..PAGE {
        let s = p.ui.page * PAGE + col;
        let x = r.x + col as i32 * cw;
        if s >= len {
            c.rect_a(x, r.y, cw - 2, r.h, BG, 0.6);
            continue;
        }
        let on_head = here && head == s as u32;
        if col % 4 < 2 {
            c.rect_a(x, r.y + 2, cw - 2, r.h - 4, WHITE, 0.03);
        }
        draw_text(c, &format!("{}", s + 1), x + cw / 2, r.y + 14, Face::S14, if on_head { accent() } else { DIM }, 0, 0.0);
        let st = sh.pats.bass(b, cur, s);
        match st.kind {
            Kind::Note => {
                let y = y_of(st.note);
                if st.slide && s > 0 {
                    if let Some(pn) = pitch_at(s - 1) {
                        c.line((x - 2) as f32, (y_of(pn) + bh / 2) as f32, (x + 6) as f32, (y + bh / 2) as f32, 3.0, mix(accent(), WHITE, 0.4));
                    }
                }
                let col_n = if st.accent { mix(accent(), WHITE, 0.35) } else { accent() };
                c.rrect(x + 2, y, cw - 6, bh, 2.0, if on_head { mix(col_n, WHITE, 0.45) } else { col_n });
                draw_text(c, &note_name(st.note), x + cw / 2 - 1, r.y + r.h - 5, Face::S14, INK, 0, 0.0);
                if st.accent {
                    c.circle((x + cw - 10) as f32, (r.y + 24) as f32, 3.0, WHITE);
                }
            }
            Kind::Tie => {
                if let Some(pn) = pitch_at(s) {
                    c.rrect(x - 2, y_of(pn) + 1, cw + 2, (bh - 2).max(2), 1.0, mix(accent(), TILE, 0.55));
                }
                draw_text(c, "TIE", x + cw / 2 - 1, r.y + r.h - 5, Face::S14, DIM, 0, 0.0);
            }
            Kind::Rest => {
                c.rect_a(x + cw / 2 - 6, top + hh / 2, 10, 2, WHITE, 0.25);
                draw_text(c, "-", x + cw / 2 - 1, r.y + r.h - 5, Face::S14, DIM, 0, 0.0);
            }
        }
        if on_head {
            c.rect_a(x, r.y + 2, cw - 2, r.h - 4, accent(), 0.16);
        }
        if s == sel {
            c.rrect_line(x, r.y + 1, cw - 2, r.h - 2, 3.0, 2.0, INK);
        }
    }
}

fn filter(c: &mut Canvas, r: Rect, b: usize, p: &Paint) {
    tile(c, r);
    let sh = p.sh;
    let cut = sh.val(bass_p(b, B_CUT));
    let k = sh.n(bass_p(b, B_RES)) * 3.9;
    let envmod = sh.n(bass_p(b, B_ENV)) * 4.5;
    let acc = sh.n(bass_p(b, B_ACC));
    let (x0, y0, w, h) = (r.x + 10, r.y + 10, r.w - 20, r.h - 20);
    let live = p.ui.env[b].cutoff(cut, envmod, acc).clamp(30.0, 15000.0);
    let reach = (cut * envmod.exp2()).clamp(30.0, 15000.0);
    let fy = |db: f32| ((30.0 - db) / 66.0).clamp(0.0, 1.0) * (h - 1) as f32;
    let fx = |f: f32| ((f.max(30.0) / 30.0).ln() / (16000.0f32 / 30.0).ln() * w as f32) as i32;
    ui_kit::tile(c, x0, y0, w, h, 4.0, mix(TILE, BG, 0.4));
    let trace = |fc: f32| -> Vec<(f32, f32)> {
        (0..w)
            .map(|i| ((x0 + i) as f32 + 0.5, y0 as f32 + 0.5 + fy(ladder_db(30.0 * (16000.0f32 / 30.0).powf(i as f32 / w as f32), fc, k))))
            .collect()
    };
    // the reach of the envelope (dotted) and the resting cutoff (dim), anti-aliased
    for p in trace(reach).iter().step_by(3) {
        c.circle_a(p.0, p.1, 0.9, accent(), 0.5);
    }
    c.polyline(&trace(cut), 1.0, INK, 0.3);
    let live_pts = trace(live);
    c.fill_under(&live_pts, (y0 + h) as f32, accent(), 0.16);
    c.polyline(&live_pts, 2.0, accent(), 1.0);
    c.rect_a(x0 + fx(live), y0, 1, h, accent(), 0.4);
    let rd = if live >= 1000.0 { format!("{:.1} kHz", live / 1000.0) } else { format!("{:.0} Hz", live) };
    draw_text(c, &rd, x0 + w - 6, y0 + 16, Face::S14, INK, 1, 0.0);
}

fn grid(c: &mut Canvas, r: Rect, half: usize, p: &Paint) {
    tile(c, r);
    let sh = p.sh;
    let cur = sh.cur_pat(2);
    let len = sh.pats.len(2, cur);
    let head = sh.step[2].load(Relaxed);
    let here = sh.clock.running() && sh.play_pat[2].load(Relaxed) as usize == cur;
    let sel = p.ui.cursor[2].min(len.saturating_sub(1));
    let rh = r.h / 6;
    let cw = (r.w - LABEL_W) as f32 / PAGE as f32;
    for col in 0..PAGE {
        let s = p.ui.page * PAGE + col;
        let x = r.x + LABEL_W + (col as f32 * cw) as i32;
        if s >= len {
            c.rect_a(x, r.y + 2, cw as i32 - 1, r.h - 4, BG, 0.6);
        } else if here && head == s as u32 {
            c.rect_a(x, r.y + 2, cw as i32 - 1, r.h - 4, accent(), 0.18);
        } else if col % 4 < 2 {
            c.rect_a(x, r.y + 2, cw as i32 - 1, r.h - 4, WHITE, 0.03);
        }
    }
    for row in 0..6usize {
        let v = half * 6 + row;
        let y = r.y + row as i32 * rh;
        let vc = VOICE_COL[v];
        if p.ui.voice == v {
            c.rrect(r.x + 4, y + 2, LABEL_W - 8, rh - 3, 3.0, mix(TILE, vc, 0.35));
        }
        c.rect(r.x + 8, y + 5, 3, rh - 9, vc);
        draw_text(c, VOICE_SHORT[v], r.x + 16, y + rh / 2 + 5, Face::M14, if p.ui.voice == v { INK } else { DIM }, -1, 0.0);
        for col in 0..PAGE {
            let s = p.ui.page * PAGE + col;
            if s >= len {
                continue;
            }
            let x = r.x + LABEL_W + (col as f32 * cw) as i32;
            let h = sh.pats.hit(cur, s, v);
            let hot = here && head == s as u32;
            if h.on {
                let face = mix(mix(vc, BG, 0.55), vc, if h.accent { 1.0 } else { 0.62 });
                c.rrect(x + 1, y + 3, cw as i32 - 3, rh - 6, 2.0, if hot { mix(face, WHITE, 0.5) } else { face });
                if h.flam {
                    c.rect(x + 3, y + 5, 3, rh - 10, WHITE);
                }
            } else {
                c.rrect(x + 1, y + 3, cw as i32 - 3, rh - 6, 2.0, mix(TILE, BG, 0.5));
            }
            if s == sel && v == p.ui.voice {
                c.rrect_line(x, y + 2, cw as i32 - 1, rh - 4, 3.0, 2.0, INK);
            }
        }
    }
}

fn meter(c: &mut Canvas, r: Rect, i: usize, p: &Paint) {
    let pk = &p.ui.peaks[i];
    c.rect(r.x, r.y, r.w, r.h, LINE);
    let fill = ((r.w - 2) as f32 * pk.level.clamp(0.0, 1.0)) as i32;
    if fill > 0 {
        c.rect(r.x + 1, r.y + 1, fill, r.h - 2, accent());
    }
    let px = r.x + 1 + ((r.w - 2) as f32 * pk.peak.clamp(0.0, 1.0)) as i32;
    c.rect(px, r.y, 2, r.h, WHITE);
}

fn gr_meter(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let gr = p.sh.gr_db.get();
    draw_text(c, &format!("GAIN REDUCTION {:.1} dB", gr), r.x + 10, r.y + 20, Face::S14, DIM, -1, 0.0);
    let w = r.w - 20;
    c.rect(r.x + 10, r.y + 28, w, 10, LINE);
    c.rect(r.x + 10, r.y + 28, (w as f32 * (gr / 12.0).clamp(0.0, 1.0)) as i32, 10, accent());
}

fn delay(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let sh = p.sh;
    let cur = sh.pick(F_DLY_TIME).min(7);
    let beats = DLY_BEATS[cur];
    let (x0, y0, w, h) = (r.x + 12, r.y + 24, r.w - 24, r.h - 36);
    let pxb = w as f32 / 6.0;
    for bt in 0..=6 {
        c.rect_a(x0 + (bt as f32 * pxb) as i32, y0, 1, h, WHITE, if bt % 4 == 0 { 0.22 } else { 0.08 });
    }
    c.rect(x0 + 1, y0 + 4, 3, h - 6, INK);
    for (n, a) in delay_taps(sh.n(F_DLY_FB) * 0.88).iter().enumerate() {
        let tx = x0 + 1 + ((n as f32 + 1.0) * beats * pxb) as i32;
        if tx > x0 + w - 3 {
            break;
        }
        let th = ((h - 8) as f32 * a.powf(0.8)).max(2.0) as i32;
        c.rect(tx, y0 + h - 4 - th, 4, th, mix(accent(), TILE, (n as f32 * 0.08).min(0.6)));
    }
    let ms = beats * 60000.0 / sh.tempo().max(1.0);
    draw_text(c, "DELAY", r.x + 12, r.y + 18, Face::S14, DIM, -1, 0.0);
    draw_text(c, &format!("{} = {:.0} ms", DLY_DIVS[cur], ms), r.x + r.w - 12, r.y + 18, Face::S14, INK, 1, 0.0);
}

fn drive(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let (x0, y0, w, h) = (r.x + 10, r.y + 24, r.w - 20, r.h - 34);
    let g = 1.0 + 12.0 * p.sh.n(F_DRV_AMT);
    let half = h as f32 / 2.0 - 4.0;
    let at = |i: i32, v: f32| ((x0 + i) as f32 + 0.5, (y0 + h / 2) as f32 + 0.5 - v * half);
    let pts: Vec<(f32, f32)> = (0..w).map(|i| at(i, drive_curve(i as f32 / (w - 1) as f32 * 2.0 - 1.0, g))).collect();
    c.polyline(&pts, 2.0, accent(), 1.0);
    for i in (0..w).step_by(4) {
        let p = at(i, i as f32 / (w - 1) as f32 * 2.0 - 1.0);
        c.circle_a(p.0, p.1, 0.8, WHITE, 0.4);
    }
    draw_text(c, "DRIVE", r.x + 10, r.y + 18, Face::S14, DIM, -1, 0.0);
    draw_text(c, &format!("x{:.1}", g), r.x + r.w - 10, r.y + 18, Face::S14, INK, 1, 0.0);
}

fn comp(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let sh = p.sh;
    let (thr, ratio, mk) = (sh.val(F_CMP_THR), sh.val(F_CMP_RATIO), sh.val(F_CMP_MAKEUP));
    let (x0, y0, w, h) = (r.x + 10, r.y + 24, r.w - 20, r.h - 34);
    let to_x = |db: f32| x0 + (((db + 48.0) / 48.0).clamp(0.0, 1.0) * (w - 1) as f32) as i32;
    let to_y = |db: f32| y0 + h - 1 - (((db + 48.0) / 48.0).clamp(0.0, 1.0) * (h - 1) as f32) as i32;
    c.rect_a(to_x(thr), y0, 1, h, accent(), 0.35);
    // the curve is drawn from unrounded positions, anti-aliased
    let fx = |db: f32| x0 as f32 + 0.5 + ((db + 48.0) / 48.0).clamp(0.0, 1.0) * (w - 1) as f32;
    let fyc = |db: f32| (y0 + h) as f32 - 0.5 - ((db + 48.0) / 48.0).clamp(0.0, 1.0) * (h - 1) as f32;
    let pts: Vec<(f32, f32)> = (0..w)
        .map(|i| {
            let db = -48.0 + i as f32 / (w - 1) as f32 * 48.0;
            (fx(db), fyc(comp_out_db(db, thr, ratio) + mk))
        })
        .collect();
    c.polyline(&pts, 2.0, accent(), 1.0);
    for i in (0..w).step_by(4) {
        let db = -48.0 + i as f32 / (w - 1) as f32 * 48.0;
        c.circle_a(fx(db), fyc(db), 0.8, WHITE, 0.35);
    }
    let in_db = level_db(sh.out_peak.get());
    if in_db > -48.0 {
        c.circle(to_x(in_db) as f32, to_y(comp_out_db(in_db, thr, ratio) + mk) as f32, 3.5, WHITE);
    }
    draw_text(c, "COMP", r.x + 10, r.y + 18, Face::S14, DIM, -1, 0.0);
}

fn limiter(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let sh = p.sh;
    let pk = &p.ui.peaks[3];
    let (x0, w) = (r.x + 12, r.w - 24);
    c.rect(x0, r.y + 10, w, 14, LINE);
    c.rect(x0 + 1, r.y + 11, ((w - 2) as f32 * pk.level.clamp(0.0, 1.0)) as i32, 12, accent());
    let ceil = sh.val(F_LIM_CEIL);
    let cx = x0 + (meter_pos(10f32.powf(ceil / 20.0)) * (w - 1) as f32) as i32;
    c.rect(cx, r.y + 6, 2, 22, WHITE);
    let pdb = if pk.peak < 0.005 { "-inf".to_string() } else { format!("{:.1}", pk.peak_db()) };
    draw_text(c, &format!("PEAK {pdb} dB    CEIL {ceil:.1} dB    GR {:.1} dB", sh.gr_db.get()), x0, r.y + 42, Face::S14, DIM, -1, 0.0);
}

fn timeline(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let sh = p.sh;
    let n = sh.song.len();
    if n == 0 {
        draw_text(c, "NO SECTIONS YET", r.x + r.w / 2, r.y + r.h / 2 + 5, Face::M14, DIM, 0, 0.0);
        return;
    }
    let first = p.ui.song_scroll.min(n.saturating_sub(1));
    let steps: Vec<usize> = (first..n).map(|i| sh.song.section_steps(&sh.pats, i)).collect();
    let blocks = timeline_blocks(&steps, r.w - 8, 24);
    let running = sh.clock.running();
    let playing = sh.sec.load(Relaxed);
    let (la, lb) = sh.song.loop_range();
    let looping = sh.song.looping();
    let lane_h = (r.h - 34) / 3;
    for (k, (bx, bw)) in blocks.iter().enumerate() {
        let i = first + k;
        let s = sh.song.get(i);
        let x = r.x + 4 + bx;
        let is_play = running && playing == i as u32;
        draw_text(c, &format!("{}", i + 1), x + 3, r.y + 14, Face::S14, if is_play { accent() } else { DIM }, -1, 0.0);
        for lane in 0..3usize {
            let pat = s.pats[lane] as usize;
            let y = r.y + 18 + lane as i32 * (lane_h + 1);
            let empty = sh.pats.is_empty(lane, pat);
            c.rrect(x + 1, y, bw - 2, lane_h, 3.0, if empty { mix(TILE, BG, 0.5) } else { mix(accent(), BG, 0.55) });
            if !empty && *bw >= 40 {
                draw_text(c, &pat_name(pat), x + 5, y + lane_h - 3, Face::S14, INK, -1, 0.0);
            }
        }
        if is_play {
            c.rrect_line(x, r.y + 16, *bw, 3 * (lane_h + 1) + 3, 4.0, 2.0, accent());
        }
        if i == p.ui.song_row {
            c.rrect_line(x - 1, r.y + 15, *bw + 2, 3 * (lane_h + 1) + 5, 4.0, 2.0, INK);
        }
        if looping && i >= la && i <= lb {
            c.rect(x + 1, r.y + r.h - 5, bw - 2, 3, WHITE);
        }
    }
}

#[allow(dead_code)]
fn unused(_: &Ui) {}
