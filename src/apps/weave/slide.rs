//! Weave's slide (house rules, no mockup): HOME is the loom itself, six tracks of steps with the playhead and the
//! chosen track large, its sixteen steps to tap; the most-used values under it. Then TRACK, STEP (the step SHAPE
//! edits), RULES, WIRE and SONG. Every +/- pair of the panel is a value here: tap selects, a drag, the platter, K2
//! or the D-pad move it, a double tap is its default. The values go through `WeaveApp::adjust` / `reset`, so the
//! pattern, undo, saves and the code behave as on the panel.

use super::*;
use crate::app::play_kit::PlayHost;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};

const N_: Bl = Bl::Normal;

// The slide's controls (its own order; the panel's fields plus the track and the rule and wire counts).
pub const C_TEMPO: usize = 0;
pub const C_SWING: usize = 1;
pub const C_KEY: usize = 2;
pub const C_SCALE: usize = 3;
pub const C_LEN: usize = 4;
pub const C_LEVEL: usize = 5;
pub const C_PAN: usize = 6;
pub const C_SOUND: usize = 7;
pub const C_MUTE: usize = 8;
pub const C_SOLO: usize = 9;
pub const C_NOTE: usize = 10;
pub const C_RATCHET: usize = 11;
pub const C_CHANCE: usize = 12;
pub const C_COND: usize = 13;
pub const C_NUDGE: usize = 14;
pub const C_RULES: usize = 15;
pub const C_RULE: usize = 16;
pub const C_KIND: usize = 17;
pub const C_RA: usize = 18;
pub const C_RB: usize = 19;
pub const C_RON: usize = 20;
pub const C_WIRES: usize = 21;
pub const C_WIRE: usize = 22;
pub const C_SRC: usize = 23;
pub const C_DST: usize = 24;
pub const C_AMT: usize = 25;
pub const C_LFO: usize = 26;
pub const C_TRACK: usize = 27;
pub const C_STEP: usize = 28;
pub const NUM: usize = 29;

/// The panel field behind a control (`None`: the slide's own).
pub fn field(i: usize) -> Option<F> {
    Some(match i {
        C_TEMPO => F::Tempo,
        C_SWING => F::Swing,
        C_KEY => F::Key,
        C_SCALE => F::Scale,
        C_LEN => F::Len,
        C_LEVEL => F::Level,
        C_PAN => F::Pan,
        C_SOUND => F::Sound,
        C_MUTE => F::Mute,
        C_SOLO => F::Solo,
        C_NOTE => F::Note,
        C_RATCHET => F::Ratchet,
        C_CHANCE => F::Chance,
        C_COND => F::Cond,
        C_NUDGE => F::Nudge,
        C_RULE => F::RuleSlot,
        C_KIND => F::RuleKind,
        C_RA => F::RuleA,
        C_RB => F::RuleB,
        C_RON => F::RuleOn,
        C_WIRE => F::WireSlot,
        C_SRC => F::WireSrc,
        C_DST => F::WireDst,
        C_AMT => F::WireAmt,
        C_LFO => F::LfoRate,
        _ => return None,
    })
}

impl WeaveApp {
    /// Where control `i` stands and how many places it has (0: none, it does nothing now).
    pub fn slide_pos(&self, i: usize) -> (i32, i32) {
        let t = self.tr();
        let s = self.cur_step();
        let rule = self.rule();
        let wire = self.wire();
        match i {
            C_TEMPO => (self.p.bpm as i32 - 40, 181),
            C_SWING => (SWINGS.iter().position(|v| *v >= self.p.swing).unwrap_or(0) as i32, SWINGS.len() as i32),
            C_KEY => (self.p.root as i32 % 12, 12),
            C_SCALE => ((self.p.scale as usize).min(SCALES.len() - 1) as i32, SCALES.len() as i32),
            C_LEN => (t.len as i32 - 1, MAXLEN as i32),
            C_LEVEL => (t.level as i32 / 5, 21),
            C_PAN => (t.pan as i32 + 8, 17),
            C_SOUND => (t.sound as i32, SOUND_COUNT as i32),
            C_MUTE => (t.mute as i32, 2),
            C_SOLO => (t.solo as i32, 2),
            C_NOTE if !is_drum(self.track) => (s.deg as i32 + DEG_LIMIT, 2 * DEG_LIMIT + 1),
            C_RATCHET => (s.ratchet as i32 - 1, 4),
            C_CHANCE => (s.chance as i32 / 5, 21),
            C_COND => (s.cond.code() as i32, COND_COUNT as i32),
            C_NUDGE => ((s.nudge as i32 + 50) / 5, 21),
            C_RULES => (t.rules.len() as i32, MAX_RULES as i32 + 1),
            C_RULE if !t.rules.is_empty() => (self.rule_sel as i32, t.rules.len() as i32),
            C_KIND => rule.map_or((0, 0), |r| (r.kind.code() as i32, RULE_KINDS.len() as i32)),
            C_RA => rule.map_or((0, 0), |r| {
                let (lo, hi, _) = r.kind.a_range();
                (r.a as i32 - lo, if hi > lo { hi - lo + 1 } else { 0 })
            }),
            C_RB => rule.map_or((0, 0), |r| {
                let (lo, hi) = r.kind.b_range();
                (r.b as i32 - lo, if hi > lo { hi - lo + 1 } else { 0 })
            }),
            C_RON => rule.map_or((0, 0), |r| (r.active as i32, 2)),
            C_WIRES => (self.p.wires.len() as i32, MAX_WIRES as i32 + 1),
            C_WIRE if !self.p.wires.is_empty() => (self.wire_sel as i32, self.p.wires.len() as i32),
            C_SRC => wire.map_or((0, 0), |w| (w.src as i32, SRC_COUNT as i32)),
            C_DST => wire.map_or((0, 0), |w| (w.dst as i32, DST_COUNT as i32)),
            C_AMT => wire.map_or((0, 0), |w| ((w.amt as i32 + 100) / 5, 41)),
            C_LFO => (self.p.lfo as i32, LFO_RATES.len() as i32),
            C_TRACK => (self.track as i32, TRACKS as i32),
            C_STEP => (self.cur as i32, (t.len as i32).max(1)),
            _ => (0, 0),
        }
    }

    pub fn slide_label(&self, i: usize) -> String {
        match i {
            C_RULES => "RULES".into(),
            C_WIRES => "WIRES".into(),
            C_TRACK => "TRACK".into(),
            C_STEP => "STEP".into(),
            _ => field(i).map(|f| self.label(f).to_string()).unwrap_or_default(),
        }
    }

    pub fn slide_value(&self, i: usize) -> String {
        match i {
            C_RULES => format!("{}", self.tr().rules.len()),
            C_WIRES => format!("{}", self.p.wires.len()),
            C_TRACK => TRACK_NAMES[self.track].to_string(),
            C_STEP => format!("{}", self.cur + 1),
            _ => field(i).map(|f| self.value(f)).unwrap_or_default(),
        }
    }

    /// One place up or down.
    fn slide_step(&mut self, i: usize, d: i32) {
        let d = d.signum();
        if d == 0 {
            return;
        }
        match i {
            C_RULES => {
                if d > 0 {
                    self.add_rule();
                } else if !self.tr().rules.is_empty() {
                    self.rule_sel = self.tr().rules.len() - 1;
                    self.remove_rule();
                }
            }
            C_WIRES => {
                if d > 0 {
                    self.add_wire();
                } else if !self.p.wires.is_empty() {
                    self.wire_sel = self.p.wires.len() - 1;
                    self.remove_wire();
                }
            }
            C_TRACK => self.select_track((self.track as i32 + d).clamp(0, TRACKS as i32 - 1) as usize),
            C_STEP => {
                let n = self.tr().len.max(1) as i32;
                self.cur = (self.cur as i32 + d).clamp(0, n - 1) as usize;
            }
            _ => {
                if let Some(f) = field(i) {
                    self.adjust(f, d, false);
                }
            }
        }
    }

    /// Walks control `i` to place `to` one place at a time (the panel's own steps, so undo and saves follow).
    fn slide_goto(&mut self, i: usize, to: i32) {
        for _ in 0..200 {
            let (pos, n) = self.slide_pos(i);
            if n < 2 || pos == to.clamp(0, n - 1) {
                return;
            }
            self.slide_step(i, (to - pos).signum());
            if self.slide_pos(i).0 == pos {
                return; // the value did not move (a wrap or an end): stop
            }
        }
    }
}

/// `WeaveApp` as the slide's controls.
pub struct Host<'a>(pub &'a mut WeaveApp);

impl PlayHost for Host<'_> {
    fn kit_control_count(&self) -> usize {
        NUM
    }
    fn kit_label(&self, i: usize) -> String {
        self.0.slide_label(i)
    }
    fn kit_value(&self, i: usize) -> String {
        self.0.slide_value(i)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        let (pos, n) = self.0.slide_pos(i);
        Some(if n < 2 { 0.0 } else { pos as f32 / (n - 1) as f32 })
    }
    fn kit_stepped(&self, i: usize) -> bool {
        self.0.slide_pos(i).1 <= 12
    }
    fn kit_steps(&self, i: usize) -> usize {
        let n = self.0.slide_pos(i).1;
        if n <= 12 { n.max(0) as usize } else { 0 }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        for _ in 0..delta.unsigned_abs().min(16) {
            self.0.slide_step(i, delta.signum());
        }
    }
    fn kit_reset(&mut self, i: usize) {
        match i {
            C_TRACK | C_STEP | C_RULES | C_WIRES | C_RULE | C_WIRE => {}
            _ => {
                if let Some(f) = field(i) {
                    self.0.reset(f);
                }
            }
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let n = self.0.slide_pos(i).1;
        if n >= 2 {
            self.0.slide_goto(i, (v.clamp(0.0, 1.0) * (n - 1) as f32).round() as i32);
        }
    }
}

pub const LIGHT: Pal = Pal { dark: false, bg: 0xeeede8, fg: 0x161716, dim: 0x67685f, hair: 0xcdccc4, acc: 0x2f7fc0, acc2: 0xc4532a, card: 0xe1e0da, card2: 0xd5d4cd, chip: 0xe1e0da, chip_t: 0x161716, on: 0x2f7fc0, on_t: 0xeeede8, mid: 0x9a9a92, core: 0x161716 };
pub const DARK: Pal = Pal { dark: true, bg: 0x101213, fg: 0xe6e9e6, dim: 0x8e938f, hair: 0x30353a, acc: 0x4aa8e8, acc2: 0xe8734a, card: 0x1d2124, card2: 0x282d31, chip: 0x1d2124, chip_t: 0xe6e9e6, on: 0x4aa8e8, on_t: 0x101213, mid: 0x5e6468, core: 0xe6e9e6 };

static PANELS: [Panel; 6] = [
    Panel { name: "LOOM", width: W },
    Panel { name: "TRACK", width: W },
    Panel { name: "STEP", width: W },
    Panel { name: "RULES", width: W },
    Panel { name: "WIRE", width: W },
    Panel { name: "SONG", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 5] = [
    Page { name: "TRACK", note: "The chosen track: level, length (1 to 32, lengths that differ drift and realign), pan, sound, mute, solo.", ctrls: &[C_LEVEL, C_LEN, C_PAN, C_SOUND, C_MUTE, C_SOLO], graph: g_track },
    Page { name: "STEP", note: "The step SHAPE edits (a long press on a step on the panel, or STEP here): chance, ratchet, when, nudge, note.", ctrls: &[C_CHANCE, C_STEP, C_RATCHET, C_COND, C_NUDGE, C_NOTE], graph: g_step },
    Page { name: "RULES", note: "Up to four rules bend the track without touching its steps. RULES adds or removes one; RULE picks which one the rest edit.", ctrls: &[C_RULES, C_RULE, C_KIND, C_RA, C_RB, C_RON], graph: g_rules },
    Page { name: "WIRE", note: "Up to four wires: the hands, the wheel, the LFO, two jacks or a track's loudness move a value.", ctrls: &[C_WIRES, C_WIRE, C_SRC, C_DST, C_AMT, C_LFO], graph: g_wire },
    Page { name: "SONG", note: "Tempo, swing and the key every pitched track is locked to.", ctrls: &[C_TEMPO, C_SWING, C_KEY, C_SCALE, C_TRACK], graph: g_song },
];

const fn bpm(b: f32) -> f32 {
    (b - 40.0) / 180.0
}
static PRESETS: [Preset; 5] = [
    Preset { name: "DUB 72", vals: &[(C_TEMPO, bpm(72.0)), (C_SWING, 0.25)] },
    Preset { name: "HIP 90", vals: &[(C_TEMPO, bpm(90.0)), (C_SWING, 0.5)] },
    Preset { name: "POP 110", vals: &[(C_TEMPO, bpm(110.0)), (C_SWING, 0.0)] },
    Preset { name: "HOUSE 124", vals: &[(C_TEMPO, bpm(124.0)), (C_SWING, 0.25)] },
    Preset { name: "DNB 172", vals: &[(C_TEMPO, bpm(172.0)), (C_SWING, 0.0)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "weave",
    title: "WEAVE",
    sub: "LOOM",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [C_TEMPO, C_LEVEL, C_LEN, C_CHANCE, C_TRACK],
    presets: &PRESETS,
    pages: &PAGES,
};

// HOME's own keys (window pixels): the track names, the chosen track's sixteen steps, play, page.
pub fn track_key(t: usize) -> Rect {
    Rect::new(24, 100 + t as i32 * 18, 74, 17)
}
pub fn step_key(i: usize) -> Rect {
    Rect::new(24 + i as i32 * 47, 216, 43, 44)
}
pub const PLAY: Rect = Rect::new(560, 52, 74, 26);
pub const PAGE: Rect = Rect::new(486, 52, 68, 26);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Track(usize),
    Step(usize),
    Play,
    Page,
}

pub fn key_at(x: f32, y: f32) -> Option<Key> {
    if PLAY.contains(x, y) {
        return Some(Key::Play);
    }
    if PAGE.contains(x, y) {
        return Some(Key::Page);
    }
    if let Some(t) = (0..TRACKS).find(|t| track_key(*t).contains(x, y)) {
        return Some(Key::Track(t));
    }
    (0..16).find(|i| step_key(*i).contains(x, y)).map(Key::Step)
}

/// The live picture: every track's steps, lengths and playhead, packed for the painters.
/// `lanes[t]`: 32 values per track (-1 past its length, 0 off, 0.4..1 on by chance); meters: TRACK, PAGE, STEP (the
/// global step, -1 stopped), CUR, PLAY, and each track's ACT.
pub fn live(app: &WeaveApp) -> crate::ui_kit::slide_kit::Live {
    let lanes = app
        .p
        .tracks
        .iter()
        .map(|t| (0..MAXLEN).map(|i| if i >= t.len as usize { -1.0 } else if t.steps[i].on { 0.4 + 0.6 * t.steps[i].chance as f32 / 100.0 } else { 0.0 }).collect())
        .collect();
    let mut meters = vec![
        ("TRACK".to_string(), app.track as f32),
        ("PAGE".to_string(), app.page as f32),
        ("STEP".to_string(), app.sh.gstep.load(Relaxed) as f32),
        ("CUR".to_string(), app.cur as f32),
        ("PLAY".to_string(), if app.transport.running() { 1.0 } else { 0.0 }),
    ];
    for t in 0..TRACKS {
        meters.push((format!("ACT{t}"), app.sh.activity[t].get()));
        meters.push((format!("LEN{t}"), app.p.tracks[t].len as f32));
    }
    let curve = app.tr().rules.iter().map(|r| if r.active { 1.0 } else { 0.0 }).collect();
    let trace = app.p.wires.iter().enumerate().map(|(k, _)| app.sh.wired[k].get()).collect();
    crate::ui_kit::slide_kit::Live { lanes, meters, curve, trace, status: app.status.clone(), running: Some(app.transport.running()) }
}

fn m(ctx: &Ctx, n: &str) -> f32 {
    ctx.meters.iter().find(|(k, _)| k == n).map(|(_, v)| *v).unwrap_or(0.0)
}

fn key(c: &mut Canvas, p: &Pal, r: Rect, label: &str, on: bool) {
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { p.acc } else { p.card }, 1.0, N_);
    txt(c, &ui_kit::elide(label, Face::S14, 0.5, r.w - 6), r.x + r.w / 2, r.y + r.h / 2 + 5, Face::S14, if on { p.on_t } else { p.fg }, 0, 0.5);
}

/// The loom: every track a thread of steps, the playhead across them.
fn loom(c: &mut Canvas, ctx: &Ctx, r: Rect, rows: usize, row_h: f32, x0: f32, w: f32) {
    let p = &ctx.pal;
    let tr = m(ctx, "TRACK") as usize;
    let g = m(ctx, "STEP") as i32;
    let cw = w / MAXLEN as f32;
    for (t, steps) in ctx.lanes.iter().enumerate().take(rows) {
        let y = r.y as f32 + t as f32 * row_h;
        let col = TRACK_RGB[t.min(TRACKS - 1)];
        let len = m(ctx, &format!("LEN{t}")).max(1.0) as i32;
        let at = if g >= 0 { g.rem_euclid(len) } else { -1 };
        let mut pen = Pen::new(c);
        if t == tr {
            pen.rect(x0 - 2.0, y, w + 4.0, row_h - 1.0, p.card, 1.0, N_);
        }
        for (i, v) in steps.iter().enumerate() {
            let x = x0 + i as f32 * cw;
            if *v < 0.0 {
                pen.rect(x + 1.0, y + row_h * 0.5 - 0.5, cw - 2.0, 1.0, p.hair, 1.0, N_);
            } else if *v > 0.0 {
                pen.rect(x + 1.0, y + 2.0, cw - 2.0, row_h - 5.0, col, *v, N_);
            } else {
                pen.rect(x + 1.0, y + row_h - 4.0, cw - 2.0, 2.0, p.hair, 1.0, N_);
            }
            if i as i32 == at {
                pen.rect(x, y, cw, row_h - 1.0, p.fg, 0.25, N_);
            }
        }
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let tr = m(ctx, "TRACK") as usize;
    let page = m(ctx, "PAGE") as usize;
    key(c, p, PLAY, if m(ctx, "PLAY") > 0.5 { "STOP" } else { "PLAY" }, m(ctx, "PLAY") > 0.5);
    key(c, p, PAGE, if page == 0 { "1-16" } else { "17-32" }, false);
    // the six threads, names to tap
    for t in 0..TRACKS {
        let k = track_key(t);
        let on = t == tr;
        let a = m(ctx, &format!("ACT{t}")).clamp(0.0, 1.0);
        Pen::new(c).disc(k.x as f32 + 5.0, k.y as f32 + 9.0, 3.0 + 2.0 * a, TRACK_RGB[t], 1.0, N_);
        txt(c, TRACK_NAMES[t], k.x + 14, k.y + 14, Face::M14, if on { p.fg } else { p.dim }, -1, 0.5);
    }
    loom(c, ctx, Rect::new(r.x, 100, r.w, 108), TRACKS, 18.0, 104.0, 672.0);
    // the chosen track's sixteen steps, large
    let col = TRACK_RGB[tr.min(TRACKS - 1)];
    let steps = ctx.lanes.get(tr).cloned().unwrap_or_default();
    let len = m(ctx, &format!("LEN{tr}")).max(1.0) as i32;
    let g = m(ctx, "STEP") as i32;
    let at = if g >= 0 { g.rem_euclid(len) } else { -1 };
    let cur = m(ctx, "CUR") as usize;
    for i in 0..16 {
        let s = page * 16 + i;
        let k = step_key(i);
        let v = steps.get(s).copied().unwrap_or(-1.0);
        let mut pen = Pen::new(c);
        if v < 0.0 {
            pen.rect(k.x as f32, k.y as f32 + k.h as f32 - 3.0, k.w as f32, 3.0, p.hair, 1.0, N_);
            continue;
        }
        pen.rect(k.x as f32, k.y as f32, k.w as f32, k.h as f32, if v > 0.0 { col } else { p.card }, if v > 0.0 { v } else { 1.0 }, N_);
        if s as i32 == at {
            pen.rect(k.x as f32, k.y as f32 + k.h as f32 - 4.0, k.w as f32, 4.0, p.fg, 1.0, N_);
        }
        if s == cur {
            pen.ring(k.x as f32 + k.w as f32 - 8.0, k.y as f32 + 8.0, 4.0, 1.5, p.fg, 1.0, N_);
        }
        if i % 4 == 0 {
            txt(c, &format!("{}", s + 1), k.x + 4, k.y + 16, Face::M14, if v > 0.0 { p.bg } else { p.dim }, -1, 0.0);
        }
    }
}

fn g_track(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let tr = m(ctx, "TRACK") as usize;
    loom(c, ctx, r, TRACKS, (r.h - 20) as f32 / TRACKS as f32, r.x as f32, r.w as f32);
    cap(c, ctx, &format!("{} \u{b7} {}", TRACK_NAMES[tr.min(TRACKS - 1)], ctx.t(C_SOUND)), r.x, r.y + r.h - 2);
}

fn g_step(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let rat = (ctx.step(C_RATCHET) + 1).min(4);
    let ch = ctx.n(C_CHANCE);
    let nudge = (ctx.n(C_NUDGE) - 0.5) * 2.0;
    let bw = r.w as f32 * 0.6;
    let x0 = r.x as f32 + (r.w as f32 - bw) / 2.0 + nudge * 30.0;
    let mut pen = Pen::new(c);
    pen.rect(r.x as f32 + (r.w as f32 - bw) / 2.0, r.y as f32 + 10.0, 1.0, r.h as f32 - 40.0, p.hair, 1.0, N_);
    for k in 0..rat {
        let w = bw / rat as f32;
        pen.rect(x0 + k as f32 * w + 2.0, r.y as f32 + 20.0, w - 4.0, (r.h as f32 - 60.0) * (0.3 + 0.7 * ch), TRACK_RGB[(m(ctx, "TRACK") as usize).min(TRACKS - 1)], 1.0, N_);
    }
    cap(c, ctx, &format!("STEP {} \u{b7} {}", ctx.t(C_STEP), ctx.t(C_COND)), r.x, r.y + r.h - 2);
}

fn g_rules(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let tr = m(ctx, "TRACK") as usize;
    let steps = ctx.lanes.get(tr).cloned().unwrap_or_default();
    let cw = r.w as f32 / MAXLEN as f32;
    for (i, v) in steps.iter().enumerate() {
        if *v > 0.0 {
            Pen::new(c).rect(r.x as f32 + i as f32 * cw + 1.0, r.y as f32 + 6.0, cw - 2.0, 30.0, TRACK_RGB[tr.min(TRACKS - 1)], *v, N_);
        }
    }
    for k in 0..MAX_RULES {
        let y = r.y as f32 + 50.0 + k as f32 * 24.0;
        let state = ctx.curve.get(k).copied();
        let mut pen = Pen::new(c);
        match state {
            Some(a) => pen.rect(r.x as f32, y, r.w as f32, 18.0, if a > 0.5 { p.acc } else { p.hair }, 1.0, N_),
            None => pen.rect(r.x as f32, y + 8.0, r.w as f32, 1.0, p.hair, 1.0, N_),
        }
    }
    cap(c, ctx, &format!("{} RULES \u{b7} {}", ctx.t(C_RULES), ctx.t(C_KIND)), r.x, r.y + r.h - 2);
}

fn g_wire(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let n = ctx.trace.len().max(1);
    let h = (r.h - 24) as f32 / MAX_WIRES as f32;
    for k in 0..MAX_WIRES {
        let y = r.y as f32 + k as f32 * h;
        let mut pen = Pen::new(c);
        pen.rect(r.x as f32, y + h - 6.0, r.w as f32, 1.0, p.hair, 1.0, N_);
        if let Some(v) = ctx.trace.get(k) {
            pen.rect(r.x as f32, y + 4.0, r.w as f32 * v.abs().clamp(0.0, 1.0), h - 12.0, if k == n - 1 { p.acc2 } else { p.acc }, 1.0, N_);
        }
    }
    cap(c, ctx, &format!("{} \u{2192} {}", ctx.t(C_SRC), ctx.t(C_DST)), r.x, r.y + r.h - 2);
}

fn g_song(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sw = ctx.n(C_SWING) * 0.4;
    let cw = r.w as f32 / 8.0;
    for i in 0..8 {
        let x = r.x as f32 + i as f32 * cw + if i % 2 == 1 { sw * cw } else { 0.0 };
        Pen::new(c).rect(x + 2.0, r.y as f32 + 30.0, cw * 0.5, 60.0, if i % 4 == 0 { p.acc } else { p.fg }, 1.0, N_);
    }
    txt(c, ctx.t(C_TEMPO), r.x + r.w / 2, r.y + 130, Face::C24, p.fg, 0, 0.0);
    cap(c, ctx, &format!("{} {}", ctx.t(C_KEY), ctx.t(C_SCALE)), r.x, r.y + r.h - 2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    fn app() -> WeaveApp {
        let mut a = slide_test_app();
        a.set_slide_dir(std::env::temp_dir().join(format!("weave-slide-{}-{:?}", std::process::id(), std::thread::current().id())));
        a
    }
    fn tap(a: &mut WeaveApp, x: f32, y: f32) {
        a.slint_pointer_wide(x, y, 0.0);
        a.slint_pointer_wide(-1.0, -1.0, 0.0);
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        let mut a = slide_test_app();
        let dir = std::env::temp_dir().join(format!("weave-slide-conf-{}", std::process::id()));
        a.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut a as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn home_taps_steps_and_tracks() {
        let mut a = app();
        let k = track_key(3);
        tap(&mut a, k.x as f32 + 20.0, k.y as f32 + 8.0);
        assert_eq!(a.track, 3);
        let was = a.tr().steps[2].on;
        let k = step_key(2);
        tap(&mut a, k.x as f32 + 10.0, k.y as f32 + 10.0);
        assert_ne!(a.tr().steps[2].on, was, "a tap on a step toggles it");
    }

    #[test]
    fn a_tap_selects_and_a_double_tap_resets() {
        let mut a = app();
        a.slide.as_mut().unwrap().snap(5);
        let x = crate::ui_kit::slide_kit::slider_x(5, 0);
        let before = a.p.bpm;
        tap(&mut a, x, 150.0);
        assert_eq!(a.p.bpm, before, "a tap only selects");
        assert_eq!(a.slide.as_ref().unwrap().lit, C_TEMPO);
        let mut h = Host(&mut a);
        h.kit_set_norm(C_TEMPO, 1.0);
        assert_eq!(a.p.bpm, 220);
        tap(&mut a, x, 150.0);
        tap(&mut a, x, 150.0);
        assert_eq!(a.p.bpm, 100, "a double tap is the default");
    }

    #[test]
    fn the_counts_add_and_remove_rules_and_wires() {
        let mut a = app();
        let n = a.tr().rules.len();
        Host(&mut a).kit_set_norm(C_RULES, 1.0);
        assert_eq!(a.tr().rules.len(), MAX_RULES);
        Host(&mut a).kit_set_norm(C_RULES, 0.0);
        assert_eq!(a.tr().rules.len(), 0);
        let _ = n;
        Host(&mut a).kit_set_norm(C_WIRES, 0.5);
        assert_eq!(a.p.wires.len(), 2);
    }
}
