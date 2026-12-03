//! Analog Drums' slide, the "Step Lamps" look: HOME is the machine's lamp matrix, sixteen voices by sixteen (or
//! thirty-two) steps, a lit lamp where a voice is written, the playing column picked out and a small level lamp for
//! every voice at the left. Then GROOVE, VOICE, MIX, KIT, BASS and BASS FX. The controls are the app's own (the dials
//! of the voice picked, the master section, the acid bass line's knobs); nothing here changes the sound.

use super::engine::{NONE, RATES, ST_ACC, ST_FLAM, ST_ON, PATTERNS};
use super::kits::{self, Kit, KITS, VOICES};
use super::ui::Id;
use super::{bass, pattern_name, DrumApp, BASS_ROWS, GLOBAL_DEFAULT};
use crate::app::play_kit::PlayHost;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Live, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;
use std::sync::atomic::Ordering::Relaxed;

pub const KIT: usize = 0;
pub const TEMPO: usize = 1;
pub const SWING: usize = 2;
pub const ACCENT: usize = 3;
pub const DRIFT: usize = 4;
pub const DRIVE: usize = 5;
pub const FILTER: usize = 6;
pub const COMP: usize = 7;
pub const FLAM_L: usize = 8;
pub const FLAM_G: usize = 9;
pub const VOICE: usize = 10;
pub const TUNE: usize = 11;
pub const DECAY: usize = 12;
pub const TONE: usize = 13;
pub const SNAP: usize = 14;
pub const LEVEL: usize = 15;
pub const PAN: usize = 16;
pub const PATTERN: usize = 17;
pub const RATE: usize = 18;
pub const B_CUT: usize = 19;
pub const B_RESO: usize = 20;
pub const B_ENV: usize = 21;
pub const B_DECAY: usize = 22;
pub const B_ACC: usize = 23;
pub const B_DRIVE: usize = 24;
pub const B_DLY: usize = 25;
pub const B_LEVEL: usize = 26;
pub const FILL: usize = 27;
pub const N: usize = 28;

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xece9e1, fg: 0x1f1d1a, dim: 0x6f6a60, hair: 0xd2cdc0, acc: 0xd6401f, acc2: 0xd99a0b, card: 0xe0dccf, card2: 0xd3cebf, chip: 0xdcd7c9, chip_t: 0x1f1d1a, on: 0xd6401f, on_t: 0xece9e1, mid: 0xa39d8f, core: 0x1f1d1a };
pub const DARK: Pal = Pal { dark: true, bg: 0x151513, fg: 0xf0ede4, dim: 0x9d988c, hair: 0x33312c, acc: 0xff5a3a, acc2: 0xffc23d, card: 0x23221e, card2: 0x302e29, chip: 0x23221e, chip_t: 0xf0ede4, on: 0xff5a3a, on_t: 0x151513, mid: 0x6d695f, core: 0xf0ede4 };

static PANELS: [Panel; 7] = [
    Panel { name: "HOME", width: W },
    Panel { name: "GROOVE", width: W },
    Panel { name: "VOICE", width: W },
    Panel { name: "MIX", width: W },
    Panel { name: "KIT", width: W },
    Panel { name: "BASS", width: W },
    Panel { name: "BASS FX", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 6] = [
    Page { name: "GROOVE", note: "Tempo and swing set the pulse; the step rate runs the pattern faster or slower than the clock; the pattern is the one that plays when this one ends.", ctrls: &[TEMPO, SWING, ACCENT, RATE, PATTERN], graph: g_groove },
    Page { name: "VOICE", note: "Pick a voice, then its four dials. Tune and decay shape the hit; tone brightens it; the fourth dial is the click or snap of the attack.", ctrls: &[VOICE, TUNE, DECAY, TONE, SNAP], graph: g_voice },
    Page { name: "MIX", note: "The voice picked: its level and where it sits. Drive, the output filter and the compressor work on the whole machine.", ctrls: &[LEVEL, PAN, DRIVE, FILTER, COMP], graph: g_mix },
    Page { name: "KIT", note: "Six kits, each of sixteen voices built by synthesis. Drift lets the circuits wander; flam sets the grace hit's level and the gap before the real one; fill rolls the last steps.", ctrls: &[KIT, DRIFT, FLAM_L, FLAM_G, FILL], graph: g_kit },
    Page { name: "BASS", note: "The acid bass line: cut off, resonance and envelope mod are the filter, decay and accent are its movement.", ctrls: &[B_CUT, B_RESO, B_ENV, B_DECAY, B_ACC], graph: g_bass },
    Page { name: "BASS FX", note: "Overdrive and the delay send colour the bass line; level sets it against the drums.", ctrls: &[B_DRIVE, B_DLY, B_LEVEL], graph: g_bassfx },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Tempo 30..300 (120 is .333); the rest are 0..1.
static PRESETS: [Preset; 6] = [
    pre!("STRAIGHT", [(TEMPO, 0.333), (SWING, 0.0), (ACCENT, 0.7), (DRIVE, 0.0), (FILTER, 1.0), (COMP, 0.0)]),
    pre!("SHUFFLE", [(TEMPO, 0.26), (SWING, 0.6), (ACCENT, 0.7), (DRIVE, 0.1), (FILTER, 1.0), (COMP, 0.1)]),
    pre!("DUB", [(TEMPO, 0.15), (SWING, 0.25), (ACCENT, 0.6), (DRIVE, 0.3), (FILTER, 0.6), (COMP, 0.3)]),
    pre!("DRIVEN", [(TEMPO, 0.39), (SWING, 0.0), (ACCENT, 0.9), (DRIVE, 0.7), (FILTER, 1.0), (COMP, 0.5)]),
    pre!("MUFFLED", [(TEMPO, 0.24), (SWING, 0.3), (ACCENT, 0.5), (DRIVE, 0.2), (FILTER, 0.35), (COMP, 0.2)]),
    pre!("BREAKNECK", [(TEMPO, 0.52), (SWING, 0.1), (ACCENT, 0.85), (DRIVE, 0.4), (FILTER, 1.0), (COMP, 0.4)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "analog_drums",
    title: "ANALOG DRUMS",
    sub: "STEP LAMPS",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [SWING, ACCENT, DRIVE, FILTER, TEMPO],
    presets: &PRESETS,
    pages: &PAGES,
};

// ------------------------------------------------------------------------------------------------ the controls

pub const NAMES: [&str; N] = ["KIT", "TEMPO", "SWING", "ACCENT", "DRIFT", "DRIVE", "OUT FILTER", "COMP", "FLAM LEVEL", "FLAM GAP", "VOICE", "TUNE", "DECAY", "TONE", "SNAP", "LEVEL", "PAN", "PATTERN", "STEP RATE", "BASS CUT", "BASS RESO", "BASS ENV", "BASS DECAY", "BASS ACCENT", "BASS DRIVE", "BASS DELAY", "BASS LEVEL", "FILL"];

fn steps(i: usize) -> usize {
    match i {
        KIT | RATE => 6,
        VOICE | PATTERN => 16,
        FILL => 2,
        _ => 0,
    }
}

/// The index of the master-section value (`global_get`) a control stands for.
fn global(i: usize) -> Option<usize> {
    match i {
        ACCENT => Some(0),
        SWING => Some(1),
        DRIFT => Some(2),
        DRIVE => Some(3),
        FILTER => Some(4),
        COMP => Some(5),
        FLAM_L => Some(6),
        FLAM_G => Some(7),
        _ => None,
    }
}

fn dial(i: usize) -> Option<usize> {
    (TUNE..=LEVEL).contains(&i).then(|| i - TUNE)
}

fn bass_param(i: usize) -> Option<usize> {
    (B_CUT..=B_LEVEL).contains(&i).then(|| BASS_ROWS[i - B_CUT])
}

pub fn label(app: &DrumApp, i: usize) -> String {
    match dial(i) {
        Some(d) if d < 4 => kits::labels(app.sh.kit(), app.voice)[d].to_string(),
        _ => NAMES[i.min(N - 1)].to_string(),
    }
}

pub fn value(app: &DrumApp, i: usize) -> String {
    let sh = &app.sh;
    if let Some(g) = global(i) {
        return app.global_text(g);
    }
    if let Some(d) = dial(i) {
        return app.dial_text(d);
    }
    if let Some(p) = bass_param(i) {
        return bass::param_text(p, sh.bass.param(p));
    }
    match i {
        KIT => sh.kit().name().to_string(),
        TEMPO if app.clock.follows() => "FOLLOW".to_string(),
        TEMPO => format!("{:.0} BPM", app.bpm()),
        VOICE => kits::long(sh.kit(), app.voice).to_string(),
        PAN => app.pan_text(),
        PATTERN => pattern_name(app.edit_pat),
        RATE => RATES[(sh.rate.load(Relaxed) as usize).min(RATES.len() - 1)].0.to_string(),
        FILL => if sh.fill.load(Relaxed) { "ON" } else { "OFF" }.to_string(),
        _ => String::new(),
    }
}

fn norm(app: &DrumApp, i: usize) -> f32 {
    let sh = &app.sh;
    if let Some(g) = global(i) {
        return app.global_get(g);
    }
    if let Some(d) = dial(i) {
        return sh.dial(app.voice, d);
    }
    if let Some(p) = bass_param(i) {
        return sh.bass.param(p);
    }
    match i {
        KIT => sh.kit.load(Relaxed) as f32 / (KITS.len() - 1) as f32,
        TEMPO => (app.bpm() - 30.0) / 270.0,
        VOICE => app.voice as f32 / (VOICES - 1) as f32,
        PAN => (sh.pan[app.voice].get() + 1.0) * 0.5,
        PATTERN => app.edit_pat as f32 / (PATTERNS - 1) as f32,
        RATE => sh.rate.load(Relaxed) as f32 / (RATES.len() - 1) as f32,
        FILL => sh.fill.load(Relaxed) as u8 as f32,
        _ => 0.0,
    }
}

impl PlayHost for DrumApp {
    fn kit_control_count(&self) -> usize {
        N
    }
    fn kit_label(&self, i: usize) -> String {
        label(self, i)
    }
    fn kit_value(&self, i: usize) -> String {
        value(self, i)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        Some(norm(self, i).clamp(0.0, 1.0))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        steps(i) > 0
    }
    fn kit_steps(&self, i: usize) -> usize {
        steps(i)
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        if i >= N {
            return;
        }
        let n = steps(i);
        if n > 0 {
            let at = (norm(self, i) * (n - 1) as f32).round() as i32;
            let to = (at + delta).clamp(0, n as i32 - 1);
            self.kit_set_norm(i, to as f32 / (n - 1) as f32);
        } else if i == TEMPO {
            if !self.clock.follows() {
                self.clock.set_bpm((self.bpm() + delta as f32).clamp(30.0, 300.0));
            }
        } else if let Some(g) = global(i) {
            self.adjust(Id::Global(g as u8), delta);
        } else if let Some(d) = dial(i) {
            self.adjust(Id::Dial(d as u8), delta);
        } else if i == PAN {
            self.adjust(Id::Pan, delta);
        } else if let Some(p) = bass_param(i) {
            self.sh.bass.set_param(p, self.sh.bass.param(p) + delta as f32 * 0.02);
        }
    }
    fn kit_reset(&mut self, i: usize) {
        if i >= N {
            return;
        }
        if let Some(g) = global(i) {
            self.global_set(g, GLOBAL_DEFAULT[g]);
        } else if let Some(d) = dial(i) {
            self.reset_value(Id::Dial(d as u8));
        } else if let Some(p) = bass_param(i) {
            self.sh.bass.set_param(p, bass::DEFAULTS[p]);
        } else {
            match i {
                KIT => self.press(Id::KitSel(Kit::Boom8.index() as u8)),
                TEMPO => {
                    if !self.clock.follows() {
                        self.clock.set_bpm(120.0)
                    }
                }
                VOICE => self.select_voice(0),
                PAN => self.reset_value(Id::Pan),
                PATTERN => self.choose_pattern(0),
                RATE => self.sh.rate.store(0, Relaxed),
                FILL => self.sh.fill.store(false, Relaxed),
                _ => {}
            }
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        if i >= N {
            return;
        }
        let v = v.clamp(0.0, 1.0);
        let at = |n: usize| (v * (n - 1) as f32).round() as usize;
        if let Some(g) = global(i) {
            self.global_set(g, v);
        } else if let Some(d) = dial(i) {
            self.sh.set_dial(self.voice, d, v);
        } else if let Some(p) = bass_param(i) {
            self.sh.bass.set_param(p, v);
        } else {
            match i {
                KIT => {
                    let k = at(KITS.len());
                    if k != self.sh.kit.load(Relaxed) as usize {
                        self.press(Id::KitSel(k as u8));
                    }
                }
                TEMPO => {
                    if !self.clock.follows() {
                        self.clock.set_bpm(30.0 + v * 270.0)
                    }
                }
                VOICE => self.select_voice(at(VOICES)),
                PAN => self.sh.pan[self.voice].set(v * 2.0 - 1.0),
                PATTERN => {
                    let p = at(PATTERNS);
                    if p != self.edit_pat {
                        self.choose_pattern(p);
                    }
                }
                RATE => self.sh.rate.store(at(RATES.len()) as u8, Relaxed),
                FILL => self.sh.fill.store(v > 0.5, Relaxed),
                _ => {}
            }
        }
    }
}

/// What the pictures read besides the controls: each voice's level and the steps of the pattern that plays (lane `v`
/// is `[level, step 0, step 1, ...]`), the playhead and the pattern's length, a caption.
pub fn live(app: &DrumApp) -> Live {
    let sh = &app.sh;
    let head = sh.playhead.load(Relaxed);
    let running = app.clock.running() && head != NONE;
    let pat = if running { sh.play_pat.load(Relaxed) as usize } else { app.edit_pat };
    let len = sh.plen(pat);
    let lanes = (0..VOICES)
        .map(|v| {
            let mut l = Vec::with_capacity(len + 1);
            l.push(sh.meters[v].get().clamp(0.0, 1.0));
            l.extend((0..len).map(|s| sh.step(pat, v, s) as f32));
            l
        })
        .collect();
    let meters = vec![("HEAD".into(), if running { head as f32 } else { -1.0 }), ("LEN".into(), len as f32)];
    let status = format!("{} \u{b7} {} \u{b7} {}", pattern_name(pat), sh.kit().name(), value(app, TEMPO));
    Live { meters, lanes, status, running: Some(app.clock.running()), ..Default::default() }
}

// ------------------------------------------------------------------------------------------------ the pictures

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let len = (ctx.meter("LEN") as usize).clamp(16, 64);
    let head = ctx.meter("HEAD");
    let show = if len > 16 { 32 } else { 16 };
    let base = if head >= 0.0 { (head as usize / show * show).min((len - 1) / show * show) } else { 0 };
    let x0 = r.x as f32 + 36.0;
    let w = r.w as f32 - 36.0 - 8.0;
    let cell = w / show as f32;
    let y0 = r.y as f32 + 26.0;
    let rh = (r.h as f32 - 26.0 - 4.0) / VOICES as f32;
    let sel = ctx.step(VOICE);
    // the playing column
    if head >= 0.0 && (head as usize) >= base && (head as usize) < base + show {
        Pen::new(c).rect(x0 + (head as usize - base) as f32 * cell, y0, cell, rh * VOICES as f32, p.card2, 1.0, N_);
    }
    // the beats
    for k in 0..=show / 4 {
        Pen::new(c).rect(x0 + (k * 4) as f32 * cell - 0.5, y0, 1.0, rh * VOICES as f32, p.hair, 1.0, N_);
    }
    let rad = (cell.min(rh) * 0.36).max(1.5);
    for v in 0..VOICES {
        let cy = y0 + (v as f32 + 0.5) * rh;
        let lane = ctx.lanes.get(v).cloned().unwrap_or_default();
        if v == sel {
            Pen::new(c).rect(x0, cy - rh * 0.5, w, rh, p.card, 0.8, N_);
            Pen::new(c).rect(r.x as f32 + 2.0, cy - rh * 0.5 + 1.0, 3.0, rh - 2.0, p.acc2, 1.0, N_);
        }
        let m = lane.first().copied().unwrap_or(0.0).sqrt().clamp(0.0, 1.0);
        Pen::new(c).rect(r.x as f32 + 10.0, cy - 1.5, 22.0, 3.0, p.hair, 1.0, N_);
        Pen::new(c).rect(r.x as f32 + 10.0, cy - 1.5, 22.0 * m, 3.0, p.acc, 1.0, N_);
        for s in 0..show {
            let idx = base + s;
            let cx = x0 + (s as f32 + 0.5) * cell;
            if idx >= len {
                continue;
            }
            let b = lane.get(1 + idx).copied().unwrap_or(0.0) as u8;
            if b & ST_ON == 0 {
                Pen::new(c).disc(cx, cy, 1.2, p.mid, 0.7, N_);
                continue;
            }
            let hit = head >= 0.0 && head as usize == idx;
            let col = if b & ST_ACC != 0 { p.acc2 } else { p.acc };
            let rr = if b & ST_ACC != 0 { rad * 1.25 } else { rad };
            Pen::new(c).disc(cx, cy, rr, col, 1.0, N_);
            if b >> 2 & 3 != 0 {
                // a ratchet: a second lamp beside the first
                Pen::new(c).disc(cx + rad * 0.9, cy, rad * 0.55, col, 1.0, N_);
            }
            if b & ST_FLAM != 0 {
                Pen::new(c).disc(cx - rad * 0.9, cy, rad * 0.5, col, 0.6, N_);
            }
            if hit {
                Pen::new(c).ring(cx, cy, rr + 2.0, 1.5, p.fg, 1.0, N_);
            }
        }
    }
    cap(c, ctx, &ctx.status, r.x + 8, r.y + 16);
    if ctx.running == Some(false) {
        txt(c, "STOPPED \u{b7} START RUNS THE MACHINE", r.x + r.w - 8, r.y + 16, Face::S14, p.acc, 1, 0.0);
    } else if len > show {
        txt(c, &format!("STEPS {}-{}", base + 1, (base + show).min(len)), r.x + r.w - 8, r.y + 16, Face::M14, p.dim, 1, 0.0);
    }
}

fn g_groove(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // eight ticks of the bar; the second of every pair leans late as swing is turned up (50% to 70%)
    let sw = 0.5 + 0.2 * ctx.n(SWING);
    let ax = r.x as f32 + 10.0;
    let aw = r.w as f32 - 20.0;
    for i in 0..8usize {
        let pair = (i / 2) as f32 * 0.25;
        let (straight, at) = if i % 2 == 0 { (pair, pair) } else { (pair + 0.125, pair + 0.25 * sw) };
        let (xs, xa) = (ax + straight * aw, ax + at * aw);
        let top = r.y as f32 + 14.0;
        Pen::new(c).rect(xs - 0.5, top, 1.0, 70.0, p.hair, 1.0, N_);
        let (col, h) = if i % 2 == 0 { (p.acc, 70.0) } else { (p.acc2, 52.0) };
        Pen::new(c).rect(xa - 2.0, top + 70.0 - h, 4.0, h, col, 1.0, N_);
    }
    txt(c, ctx.t(TEMPO), r.x + r.w / 2, r.y + 134, Face::C46, p.fg, 0, 0.0);
    txt(c, &format!("{} \u{b7} {} \u{b7} {}", ctx.t(PATTERN), ctx.t(RATE), ctx.t(SWING)), r.x + r.w / 2, r.y + 164, Face::M14, p.dim, 0, 0.0);
}

fn g_voice(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (d, tone, snap) = (ctx.n(DECAY), ctx.n(TONE), ctx.n(SNAP));
    txt(c, ctx.t(VOICE), r.x + 4, r.y + 16, Face::S14, p.fg, -1, 0.0);
    let area = Rect::new(r.x + 4, r.y + 28, r.w - 8, 104);
    grid(c, ctx, area, 4, 2);
    // the hit: how long it rings, with the bright part fading sooner, and the click at the very start
    fill_under(c, area, 48, p.acc, 0.22, |u| (-u * (2.0 + 14.0 * (1.0 - d))).exp());
    plot(c, area, 48, 2.0, p.acc, |u| (-u * (2.0 + 14.0 * (1.0 - d))).exp());
    plot(c, area, 48, 1.5, p.acc2, |u| (-u * (5.0 + 24.0 * (1.0 - d))).exp() * tone);
    Pen::new(c).rect(area.x as f32, area.y as f32 + area.h as f32 * (1.0 - snap), 3.0, area.h as f32 * snap, p.fg, 1.0, N_);
    // the tuning, on a rule under the picture
    let ry = (r.y + 150) as f32;
    Pen::new(c).rect(area.x as f32, ry, area.w as f32, 2.0, p.hair, 1.0, N_);
    Pen::new(c).disc(area.x as f32 + ctx.n(TUNE) * area.w as f32, ry + 1.0, 5.0, p.acc, 1.0, N_);
    cap(c, ctx, &format!("TUNE {}", ctx.t(TUNE)), r.x + 4, r.y + 172);
}

fn g_mix(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sel = ctx.step(VOICE);
    let area = Rect::new(r.x + 4, r.y + 8, r.w - 8, 112);
    let bw = area.w as f32 / VOICES as f32;
    Pen::new(c).rect(area.x as f32, (area.y + area.h) as f32, area.w as f32, 1.0, p.hair, 1.0, N_);
    for v in 0..VOICES {
        let m = ctx.lanes.get(v).and_then(|l| l.first()).copied().unwrap_or(0.0).sqrt().clamp(0.0, 1.0);
        let h = (2.0 + m * (area.h as f32 - 2.0)).min(area.h as f32);
        let col = if v == sel { p.acc2 } else { p.acc };
        Pen::new(c).rect(area.x as f32 + v as f32 * bw + 1.0, (area.y + area.h) as f32 - h, bw - 2.0, h, col, if v == sel { 1.0 } else { 0.8 }, N_);
    }
    // the pan rule
    let ry = (r.y + 142) as f32;
    Pen::new(c).rect(area.x as f32, ry, area.w as f32, 2.0, p.hair, 1.0, N_);
    Pen::new(c).rect(area.x as f32 + area.w as f32 * 0.5 - 1.0, ry - 5.0, 2.0, 12.0, p.mid, 1.0, N_);
    Pen::new(c).disc(area.x as f32 + ctx.n(PAN) * area.w as f32, ry + 1.0, 5.0, p.acc, 1.0, N_);
    cap(c, ctx, &format!("{} \u{b7} LEVEL {} \u{b7} PAN {}", ctx.t(VOICE), ctx.t(LEVEL), ctx.t(PAN)), r.x + 4, r.y + 170);
}

fn g_kit(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sel = ctx.step(KIT);
    let rh = (r.h - 8) as f32 / KITS.len() as f32;
    for (k, kit) in KITS.iter().enumerate() {
        let cy = r.y as f32 + 4.0 + (k as f32 + 0.5) * rh;
        if k == sel {
            Pen::new(c).rect(r.x as f32, cy - rh * 0.5 + 1.0, r.w as f32, rh - 2.0, p.acc, 1.0, N_);
            txt(c, kit.name(), r.x + 12, (cy + 5.0) as i32, Face::S14, p.on_t, -1, 0.0);
        } else {
            Pen::new(c).rect(r.x as f32, cy + rh * 0.5 - 1.0, r.w as f32, 1.0, p.hair, 1.0, N_);
            txt(c, kit.name(), r.x + 12, (cy + 5.0) as i32, Face::M14, p.dim, -1, 0.0);
        }
    }
}

fn g_bass(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (cut, reso, env) = (ctx.n(B_CUT), ctx.n(B_RESO), ctx.n(B_ENV));
    let area = Rect::new(r.x + 4, r.y + 12, r.w - 8, 130);
    grid(c, ctx, area, 4, 2);
    // the filter's response; the envelope opens it up to the ghost curve
    let curve = move |fc: f32| {
        move |u: f32| {
            let bump = reso * 0.5 * (-((u - fc) / 0.06).powi(2)).exp();
            if u < fc { 0.55 + bump } else { 0.55 * (-(u - fc) * 14.0).exp() + bump }
        }
    };
    let fc = 0.1 + 0.6 * cut;
    plot(c, area, 64, 1.5, p.mid, curve((fc + 0.3 * env).min(0.95)));
    fill_under(c, area, 64, p.acc, 0.22, curve(fc));
    plot(c, area, 64, 2.0, p.acc, curve(fc));
    cap(c, ctx, &format!("CUT {} \u{b7} RESO {}", ctx.t(B_CUT), ctx.t(B_RESO)), r.x + 4, r.y + 164);
}

fn g_bassfx(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (od, dly, lvl) = (ctx.n(B_DRIVE), ctx.n(B_DLY), ctx.n(B_LEVEL));
    // the overdrive's transfer curve, and the echoes of the delay send under it
    let area = Rect::new(r.x + 4, r.y + 8, r.w - 70, 100);
    grid(c, ctx, area, 2, 2);
    let k = 1.0 + 9.0 * od;
    plot(c, area, 48, 2.0, p.acc, |u| 0.5 + 0.5 * ((u * 2.0 - 1.0) * k).tanh() / k.tanh());
    let ey = (r.y + 150) as f32;
    for i in 0..5 {
        let h = 6.0 + 22.0 * dly * 0.7f32.powi(i);
        Pen::new(c).rect(area.x as f32 + 10.0 + i as f32 * 26.0, ey - h, 10.0, h, p.acc2, 1.0, N_);
    }
    // the level, as a rule beside it
    let bx = (r.x + r.w - 40) as f32;
    Pen::new(c).rect(bx, (r.y + 8) as f32, 8.0, 100.0, p.hair, 1.0, N_);
    Pen::new(c).rect(bx, (r.y + 108) as f32 - 100.0 * lvl, 8.0, 100.0 * lvl, p.acc, 1.0, N_);
    cap(c, ctx, &format!("DRIVE {} \u{b7} DELAY {}", ctx.t(B_DRIVE), ctx.t(B_DLY)), r.x + 4, r.y + 172);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_the_controls_and_the_slide_lists_them_all() {
        let app = super::super::slide_test_app();
        assert_eq!(app.kit_control_count(), N);
        for i in 0..N {
            assert!(!app.kit_label(i).is_empty(), "control {i}");
            assert!(!app.kit_value(i).is_empty(), "control {i} has a value");
        }
        for (i, n) in NAMES.iter().enumerate() {
            if dial(i).map_or(true, |d| d == 4) {
                assert_eq!(app.kit_label(i), *n);
            }
        }
    }

    #[test]
    fn every_control_sets_and_reads_back_and_resets() {
        let mut app = super::super::slide_test_app();
        for i in 0..N {
            for want in [0.0f32, 1.0] {
                app.kit_set_norm(i, want);
                let got = app.kit_norm(i).unwrap();
                assert!((got - want).abs() < 0.02, "control {} ({}) went to {got} for {want}", i, NAMES[i]);
            }
            app.kit_reset(i);
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("analog-drums-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
