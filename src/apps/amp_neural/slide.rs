//! Neural Amp's slide, the "Kurvan" look (a measuring instrument): HOME draws the amp's own two curves big -- the
//! first triode stage (Gain, the asymmetric tanh of `dsp.rs` with its 0.75 ceiling on the negative side) and the power
//! stage of `amps.rs` (headroom * tanh(drive * x / headroom), drive from Master^1.5 inside the voice's limits, Sag
//! shrinking the headroom, dashed at full sag) -- with the rig, the scenes, BYPASS, the CLIP and GATE lamps and the
//! five amps as a list. With Neural Model chosen there is no fixed curve and the picture says so. Then the app's own
//! seven views: AMP, CAB, FX, CHAIN, RIG, LIBRARY, TUNER.
//!
//! The controls are the app's menu rows (`slint_rows`): 0 Input, 1 Scene, 2 Rig, 3 Neural Model, 4 IR A, 5 IR B, then
//! every setting of `params.rs` at 6 + its index. Nothing here changes the sound.

use super::params::*;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};

pub const C_INPUT: usize = 0;
pub const C_SCENE: usize = 1;
pub const C_RIG: usize = 2;
pub const C_MODEL: usize = 3;
pub const C_IRA: usize = 4;
pub const C_IRB: usize = 5;
/// The control of setting `p`.
pub const fn cp(p: usize) -> usize {
    6 + p
}
const AMP: usize = cp(P_AMP);
const GAIN: usize = cp(P_GAIN);
const BASS: usize = cp(P_BASS);
const MID: usize = cp(P_MID);
const TREBLE: usize = cp(P_TREBLE);
const PRES: usize = cp(P_PRES);
const MASTER: usize = cp(P_MASTER);
const SAG: usize = cp(P_SAG);

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf3f1ec, fg: 0x191919, dim: 0x7b7a78, hair: 0xcccac6, acc: 0xb02a4a, acc2: 0x2a6a5a, card: 0xe4e2dd, card2: 0xd7d5d1, chip: 0xe4e2dd, chip_t: 0x191919, on: 0xb02a4a, on_t: 0xf3f1ec, mid: 0x9c9b98, core: 0x191919 };
pub const DARK: Pal = Pal { dark: true, bg: 0x131313, fg: 0xf1efe9, dim: 0x8d8c89, hair: 0x3b3b3a, acc: 0xf06a8a, acc2: 0x6ad0b0, card: 0x232222, card2: 0x30302f, chip: 0x232222, chip_t: 0xf1efe9, on: 0xf06a8a, on_t: 0x131313, mid: 0x6c6b69, core: 0xf1efe9 };

static PANELS: [Panel; 8] = [
    Panel { name: "KURVAN", width: W },
    Panel { name: "AMP", width: W },
    Panel { name: "CAB", width: W },
    Panel { name: "FX", width: W },
    Panel { name: "CHAIN", width: W },
    Panel { name: "RIG", width: W },
    Panel { name: "LIBRARY", width: W },
    Panel { name: "TUNER", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 7] = [
    Page { name: "AMP", note: "The amp and how it is driven: the stack before or after it, oversampling, presence and sag. Neural Model plays the capture chosen in LIBRARY.", ctrls: &[AMP, PRES, SAG, cp(P_BOOST_ON), cp(P_EQPOS), cp(P_OS)], graph: g_amp },
    Page { name: "CAB", note: "A built-in cabinet (two microphones) or User IR with your .wav files. The bars are the two mics' responses; the marks are the cuts.", ctrls: &[cp(P_CAB), C_IRA, C_IRB, cp(P_MIC), cp(P_LOW_CUT), cp(P_HIGH_CUT)], graph: g_cab },
    Page { name: "FX", note: "The delay's echoes and the reverb's decay to -60 dB, as the app works them out. Switch them in CHAIN.", ctrls: &[cp(P_DLY_TIME), cp(P_DLY_FB), cp(P_DLY_MIX), cp(P_REV_DECAY), cp(P_REV_DAMP), cp(P_REV_MIX)], graph: g_fx },
    Page { name: "CHAIN", note: "Nine blocks, input to output. Gate all the way down is off. Latency is the cabinet's block and the oversampling.", ctrls: &[cp(P_GATE), cp(P_BOOST_ON), cp(P_CAB_ON), cp(P_DLY_ON), cp(P_REV_ON), cp(P_OUT)], graph: g_chain },
    Page { name: "RIG", note: "Five factory rigs and yours. A scene holds the first 36 settings. Double-tap RIG to save the rig to the card.", ctrls: &[C_RIG, C_SCENE, C_INPUT, cp(P_LEVEL_MATCH), cp(P_BYPASS)], graph: g_rig },
    Page { name: "LIBRARY", note: "The captures on hand with their real-time cost (warning at 50%, refused at 80%). Choosing one sets the amp to Neural Model.", ctrls: &[C_MODEL, AMP, cp(P_AMP_IN), cp(P_AMP_OUT)], graph: g_lib },
    Page { name: "TUNER", note: "Play a string. Tuner Mute silences the output while this screen is up.", ctrls: &[cp(P_REF), cp(P_TUNER_MUTE)], graph: g_tuner },
];

/// Amp choice `k` (0..4) as a position.
const fn amp(k: usize) -> f32 {
    k as f32 / 4.0
}
static PRESETS: [Preset; 7] = [
    Preset { name: "SCENE A", vals: &[(C_SCENE, 0.0)] },
    Preset { name: "SCENE B", vals: &[(C_SCENE, 0.5)] },
    Preset { name: "SCENE C", vals: &[(C_SCENE, 1.0)] },
    Preset { name: "CLEAN", vals: &[(AMP, amp(0))] },
    Preset { name: "CRUNCH", vals: &[(AMP, amp(1))] },
    Preset { name: "HI-GAIN", vals: &[(AMP, amp(2))] },
    Preset { name: "BASS", vals: &[(AMP, amp(3))] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "amp_neural",
    title: "NEURAL AMP",
    sub: "KURVAN",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [GAIN, BASS, MID, TREBLE, MASTER],
    presets: &PRESETS,
    pages: &PAGES,
};

// ------------------------------------------------------------------------------------------------ the curves

/// First stage gain at Gain 0 and 1, and power drive at Master 0 and 1, per built-in amp (`amps.rs`).
pub const STAGE: [(f32, f32); 4] = [(0.9, 3.4), (1.2, 14.0), (1.0, 28.0), (0.7, 9.0)];
pub const DRIVE: [(f32, f32); 4] = [(0.3, 2.2), (0.5, 4.2), (0.4, 2.8), (0.3, 2.4)];

/// The asymmetric triode of `dsp.rs`: tanh, with a 0.75 ceiling on the negative side.
pub fn triode(a: f32) -> f32 {
    if a >= 0.0 { a.tanh() } else { 0.75 * (a / 0.75).tanh() }
}
/// The first stage's gain at Gain `g` (0..1): `amps.rs` blends on Gain^1.6.
pub fn stage_gain(amp: usize, g: f32) -> f32 {
    let (a, b) = STAGE[amp.min(3)];
    a + (b - a) * g.clamp(0.0, 1.0).powf(1.6)
}
/// The power stage at Master `m`, Sag `s`, supply envelope `env` (0 idle, 1 fully loaded).
pub fn power(amp: usize, m: f32, s: f32, env: f32, x: f32) -> f32 {
    let (a, b) = DRIVE[amp.min(3)];
    let drive = a + (b - a) * m.clamp(0.0, 1.0).powf(1.5);
    let h = 1.0 - 0.7 * s.clamp(0.0, 1.0) * env;
    h * (drive * x / h).tanh()
}

fn amp_of(ctx: &Ctx) -> usize {
    ctx.step(AMP).min(4)
}

/// A curve over -1..1 in, -1..1 out, across `r`; dashed when `dash`.
fn trace(c: &mut Canvas, r: Rect, col: u32, t: f32, dash: bool, f: impl Fn(f32) -> f32) {
    let n = 97;
    let pts: Vec<(f32, f32)> = (0..n).map(|i| {
        let u = i as f32 / (n - 1) as f32 * 2.0 - 1.0;
        (r.x as f32 + (u + 1.0) / 2.0 * r.w as f32, r.y as f32 + r.h as f32 / 2.0 - f(u).clamp(-1.0, 1.0) * r.h as f32 / 2.0 * 0.94)
    }).collect();
    if dash {
        for k in (0..n - 1).step_by(6) {
            Pen::new(c).polyline(&pts[k..(k + 4).min(n)], t, col, 1.0);
        }
    } else {
        Pen::new(c).polyline(&pts, t, col, 1.0);
    }
}

fn outline(c: &mut Canvas, r: Rect, col: u32) {
    let mut p = Pen::new(c);
    let (x, y, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    p.rect(x, y, w, 1.0, col, 1.0, N_);
    p.rect(x, y + h - 1.0, w, 1.0, col, 1.0, N_);
    p.rect(x, y, 1.0, h, col, 1.0, N_);
    p.rect(x + w - 1.0, y, 1.0, h, col, 1.0, N_);
}

/// The two curves (or the neural capture's note) in `r`.
pub fn curves(c: &mut Canvas, ctx: &Ctx, r: Rect, big: bool) {
    let p = &ctx.pal;
    outline(c, r, p.hair);
    let (cx, cy) = ((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32);
    Pen::new(c).rect(r.x as f32, cy, r.w as f32, 1.0, p.hair, 1.0, N_);
    Pen::new(c).rect(cx, r.y as f32, 1.0, r.h as f32, p.hair, 1.0, N_);
    let a = amp_of(ctx);
    if a == 4 {
        for k in 0..12 {
            let (u0, u1) = (k as f32 / 12.0, (k as f32 + 0.5) / 12.0);
            Pen::new(c).line(r.x as f32 + u0 * r.w as f32, (r.y + r.h) as f32 - u0 * r.h as f32, r.x as f32 + u1 * r.w as f32, (r.y + r.h) as f32 - u1 * r.h as f32, 1.0, p.hair, 1.0, N_);
        }
        txt(c, "NEURAL CAPTURE", cx as i32, cy as i32 - 8, Face::C14, p.fg, 0, 1.0);
        txt(c, "no fixed curve", cx as i32, cy as i32 + 16, Face::R14, p.dim, 0, 0.0);
        return;
    }
    let (g, m, s) = (ctx.n(GAIN), ctx.n(MASTER), ctx.n(SAG));
    let sg = stage_gain(a, g);
    trace(c, r, p.acc, if big { 3.5 } else { 2.5 }, false, |u| triode(u * sg));
    trace(c, r, p.fg, 2.0, false, |u| power(a, m, s, 0.0, u * 2.0));
    if s > 0.0 {
        trace(c, r, p.dim, 2.0, true, |u| power(a, m, s, 1.0, u * 2.0));
    }
}

// ------------------------------------------------------------------------------------------------ live readings

/// An exact meter (`Ctx::meter` matches by the name's start).
fn mv(ctx: &Ctx, name: &str) -> f32 {
    ctx.meters.iter().find(|(n, _)| n == name).map(|(_, v)| *v).unwrap_or(0.0)
}
/// The meters listed under `prefix` (rigs "R:", captures "M:"), in order.
fn listed<'a>(ctx: &'a Ctx, prefix: &str) -> Vec<(&'a str, f32)> {
    ctx.meters.iter().filter_map(|(n, v)| n.strip_prefix(prefix).map(|s| (s, *v))).collect()
}

fn lamp(c: &mut Canvas, ctx: &Ctx, x: i32, y: i32, on: bool, name: &str) {
    let p = &ctx.pal;
    Pen::new(c).disc(x as f32 + 6.0, y as f32 - 5.0, 6.0, if on { p.acc } else { p.hair }, 1.0, N_);
    txt(c, name, x + 18, y, Face::M14, p.dim, -1, 0.0);
}

fn bar(c: &mut Canvas, ctx: &Ctx, x: i32, y: i32, w: i32, label: &str, v: f32) {
    let p = &ctx.pal;
    txt(c, label, x, y + 11, Face::M14, p.dim, -1, 0.0);
    Pen::new(c).rect(x as f32 + 40.0, y as f32, w as f32 - 40.0, 10.0, p.card2, 1.0, N_);
    Pen::new(c).rect(x as f32 + 40.0, y as f32, ((w as f32 - 40.0) * v.clamp(0.0, 1.0)).max(2.0), 10.0, p.acc, 1.0, N_);
}

fn chip(c: &mut Canvas, ctx: &Ctx, r: Rect, label: &str, on: bool) {
    let p = &ctx.pal;
    if on {
        Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, p.acc, 1.0, N_);
    } else {
        outline(c, r, p.fg);
    }
    txt(c, label, r.x + r.w / 2, r.y + r.h / 2 + 5, Face::C14, if on { p.on_t } else { p.fg }, 0, 1.0);
}

// ------------------------------------------------------------------------------------------------ HOME

/// The curve box on HOME.
pub const CURVE: Rect = Rect::new(24, 100, 158, 158);

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    curves(c, ctx, CURVE, true);
    // the legend under the box would crowd the macros; it sits beside it
    let lx = CURVE.x + CURVE.w + 16;
    Pen::new(c).rect(lx as f32, 112.0, 16.0, 3.0, p.acc, 1.0, N_);
    txt(c, "TRIODE", lx + 22, 118, Face::C14, p.dim, -1, 1.0);
    Pen::new(c).rect(lx as f32, 132.0, 16.0, 2.0, p.fg, 1.0, N_);
    txt(c, "POWER", lx + 22, 138, Face::C14, p.dim, -1, 1.0);
    Pen::new(c).rect(lx as f32, 152.0, 6.0, 2.0, p.dim, 1.0, N_);
    Pen::new(c).rect(lx as f32 + 10.0, 152.0, 6.0, 2.0, p.dim, 1.0, N_);
    txt(c, "FULL SAG", lx + 22, 158, Face::C14, p.dim, -1, 1.0);
    // the rig, its input and what plays
    let mx = 300;
    txt(c, &ui_kit::elide(&ctx.status.to_uppercase(), Face::C24, 1.0, 230), mx, 124, Face::C24, p.fg, -1, 1.0);
    txt(c, &ui_kit::elide(&format!("IN {}", ctx.t(C_INPUT)), Face::M14, 0.0, 230), mx, 146, Face::M14, p.dim, -1, 0.0);
    let line = if amp_of(ctx) == 4 { format!("MODEL {}", ctx.t(C_MODEL)) } else { format!("{} \u{b7} {} OS", ctx.t(AMP), ctx.t(cp(P_OS))) };
    txt(c, &ui_kit::elide(&line.to_uppercase(), Face::C14, 1.0, 230), mx, 166, Face::C14, p.dim, -1, 1.0);
    let scene = ctx.step(C_SCENE);
    for k in 0..3 {
        chip(c, ctx, Rect::new(mx + k * 50, 182, 44, 30), ["A", "B", "C"][k as usize], scene == k as usize);
    }
    chip(c, ctx, Rect::new(mx + 156, 182, 78, 30), "BYPASS", ctx.t(cp(P_BYPASS)) == "On");
    lamp(c, ctx, mx, 240, mv(ctx, "CLIP") > 0.0, "CLIP");
    lamp(c, ctx, mx + 64, 240, mv(ctx, "GATE") > 0.5, "GATE");
    txt(c, &format!("CPU {:.0}%", mv(ctx, "CPU") * 100.0), mx + 234, 240, Face::M14, p.dim, 1, 0.0);
    // the five amps
    let a = amp_of(ctx);
    for (k, n) in AMP_CHOICES.iter().enumerate() {
        let on = a == k;
        txt(c, &n.to_uppercase(), 776, 124 + k as i32 * 26, if on { Face::C24 } else { Face::C14 }, if on { p.acc } else { p.fg }, 1, 1.0);
    }
    bar(c, ctx, 560, 240, 216, "IN", mv(ctx, "IN"));
    let _ = (BASS, MID, TREBLE, PRES);
}

// ------------------------------------------------------------------------------------------------ the pages

fn g_amp(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    curves(c, ctx, Rect::new(r.x, r.y, r.w, 104), false);
    let lines: Vec<String> = listed(ctx, "I:").iter().map(|(s, _)| s.to_string()).collect();
    for (i, l) in lines.iter().take(3).enumerate() {
        txt(c, &ui_kit::elide(l, Face::M14, 0.0, r.w), r.x, r.y + 124 + i as i32 * 18, if i == 0 { Face::S14 } else { Face::M14 }, if i == 0 { p.fg } else { p.dim }, -1, 0.0);
    }
}

fn g_cab(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let a = ctx.lanes.first().cloned().unwrap_or_default();
    let b = ctx.lanes.get(1).cloned().unwrap_or_default();
    let n = a.len().min(b.len());
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 30);
    let base = (area.y + area.h) as f32;
    let mix = ctx.n(cp(P_MIC));
    if n > 0 {
        let cw = area.w as f32 / n as f32;
        for k in 0..n {
            let h = |v: f32| ((v + 30.0) / 50.0).clamp(0.02, 1.0) * area.h as f32;
            let x = area.x as f32 + k as f32 * cw;
            Pen::new(c).rect(x, base - h(a[k]), (cw * 0.5).max(1.0), h(a[k]), p.acc, 0.35 + 0.65 * (1.0 - mix), N_);
            Pen::new(c).rect(x + cw * 0.5, base - h(b[k]), (cw * 0.5).max(1.0), h(b[k]), p.acc2, 0.35 + 0.65 * mix, N_);
        }
    }
    // the cuts on the same log axis (30 Hz .. 18 kHz)
    let at = |hz: f32| area.x as f32 + ((hz / 30.0).ln() / (18_000.0f32 / 30.0).ln()).clamp(0.0, 1.0) * area.w as f32;
    let lo = low_cut_hz((ctx.n(cp(P_LOW_CUT)) * 100.0).round() as i32);
    let hi = high_cut_hz((ctx.n(cp(P_HIGH_CUT)) * 100.0).round() as i32);
    for x in [at(lo), at(hi)] {
        Pen::new(c).rect(x - 1.0, area.y as f32, 2.0, area.h as f32, p.fg, 1.0, N_);
    }
    Pen::new(c).rect(area.x as f32, base, area.w as f32, 1.0, p.hair, 1.0, N_);
    cap(c, ctx, &ui_kit::elide(&format!("MIC A \u{b7} MIC B  {}", ctx.t(cp(P_CAB))), Face::M14, 0.0, r.w), r.x, r.y + r.h - 4);
}

fn g_fx(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let half = (r.h - 24) / 2;
    // the echoes (ui.rs fx_view)
    let time = 20.0 + ctx.n(cp(P_DLY_TIME)) * 980.0;
    let fb = ctx.n(cp(P_DLY_FB)) * 0.95;
    let mix = ctx.n(cp(P_DLY_MIX));
    let on = ctx.t(cp(P_DLY_ON)) == "On";
    let base = (r.y + half) as f32;
    let span = 6000.0;
    for k in 1..=8 {
        let t = time * k as f32;
        if t > span {
            break;
        }
        let h = ((half as f32 - 14.0) * fb.powi(k - 1) * (0.35 + 0.65 * mix)).max(2.0);
        Pen::new(c).rect(r.x as f32 + t / span * r.w as f32, base - h, 4.0, h, p.acc, if on { 1.0 } else { 0.3 }, N_);
    }
    txt(c, "ECHOES", r.x, r.y + 12, Face::C14, p.dim, -1, 1.0);
    // the decay to -60 dB
    let t60 = mv(ctx, "T60").max(0.05);
    let pre = ctx.n(cp(P_REV_PRE)) * 0.1;
    let rmix = ctx.n(cp(P_REV_MIX));
    let ron = ctx.t(cp(P_REV_ON)) == "On";
    let base2 = (r.y + 2 * half + 6) as f32;
    let span2 = (t60 * 1.25 + 0.2).max(1.0);
    for k in 0..30 {
        let tm = k as f32 / 30.0 * span2;
        let db = if tm < pre { -60.0 } else { -60.0 * (tm - pre) / t60 };
        let h = (((db + 60.0) / 60.0).clamp(0.0, 1.0) * (half as f32 - 14.0) * (0.35 + 0.65 * rmix)).max(2.0);
        Pen::new(c).rect(r.x as f32 + k as f32 * r.w as f32 / 30.0, base2 - h, 4.0, h, p.acc2, if ron { 1.0 } else { 0.3 }, N_);
    }
    txt(c, &format!("DECAY {t60:.1} S"), r.x, r.y + half + 20, Face::C14, p.dim, -1, 1.0);
}

fn g_chain(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let on = |i: usize| ctx.t(cp(i)) == "On";
    let gate_on = ctx.t(cp(P_GATE)) != "Off";
    let blocks: [(&str, bool); 9] = [("INPUT", true), ("GATE", gate_on), ("BOOST", on(P_BOOST_ON)), ("EQ", true), ("AMP", true), ("CAB", on(P_CAB_ON)), ("DELAY", on(P_DLY_ON)), ("REVERB", on(P_REV_ON)), ("OUTPUT", true)];
    let bw = (r.w - 8) / 3;
    for (i, (n, live)) in blocks.iter().enumerate() {
        let (col, row) = (i as i32 % 3, i as i32 / 3);
        let b = Rect::new(r.x + col * (bw + 4), r.y + row * 38, bw, 32);
        chip(c, ctx, b, n, *live);
    }
    bar(c, ctx, r.x, r.y + 122, r.w, "IN", mv(ctx, "IN"));
    bar(c, ctx, r.x, r.y + 140, r.w, "OUT", mv(ctx, "OUT"));
    txt(c, &format!("LATENCY {:.1} MS", mv(ctx, "LAT")), r.x, r.y + r.h - 2, Face::C14, p.dim, -1, 1.0);
}

fn rows(c: &mut Canvas, ctx: &Ctx, r: Rect, list: &[(&str, f32)], sel: usize, extra: impl Fn(f32) -> String) {
    let p = &ctx.pal;
    let first = sel.saturating_sub(4).min(list.len().saturating_sub(7));
    for (k, (n, v)) in list.iter().enumerate().skip(first).take(7) {
        let y = r.y + 16 + (k - first) as i32 * 22;
        let on = k == sel;
        if on {
            Pen::new(c).rect(r.x as f32 - 4.0, y as f32 - 15.0, r.w as f32 + 8.0, 21.0, p.acc, 1.0, N_);
        }
        let e = extra(*v);
        let ew = if e.is_empty() { 0 } else { ui_kit::width(&e, Face::M14, 0.0) + 8 };
        txt(c, &ui_kit::elide(n, Face::M14, 0.0, r.w - ew), r.x, y, Face::M14, if on { p.on_t } else { p.fg }, -1, 0.0);
        if !e.is_empty() {
            txt(c, &e, r.x + r.w, y, Face::M14, if on { p.on_t } else { p.dim }, 1, 0.0);
        }
    }
    if list.is_empty() {
        cap(c, ctx, "nothing here yet", r.x, r.y + 16);
    }
}

fn g_rig(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let list = listed(ctx, "R:");
    rows(c, ctx, r, &list, mv(ctx, "RSEL") as usize, |_| String::new());
}

fn g_lib(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let list = listed(ctx, "M:");
    // the first row is "none"; its cost is -1
    rows(c, ctx, r, &list, mv(ctx, "MSEL") as usize, |v| if v < 0.0 { String::new() } else { format!("{:.0}%", v * 100.0) });
}

fn g_tuner(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let has = mv(ctx, "PITCH") > 0.5;
    let cents = mv(ctx, "CENTS");
    let note = listed(ctx, "N:").first().map(|(s, _)| s.to_string()).unwrap_or_else(|| "--".into());
    let good = has && cents.abs() < 5.0;
    txt(c, &note, r.x + r.w / 2, r.y + 74, Face::C46, if good { p.acc } else { p.fg }, 0, 0.0);
    let cy = (r.y + 110) as f32;
    for k in -5..=5 {
        let x = r.x as f32 + r.w as f32 / 2.0 + k as f32 * r.w as f32 / 11.0;
        Pen::new(c).rect(x - 0.5, cy - if k == 0 { 12.0 } else { 6.0 }, 1.0, if k == 0 { 24.0 } else { 12.0 }, p.hair, 1.0, N_);
    }
    if has {
        let x = r.x as f32 + r.w as f32 / 2.0 + (cents / 50.0).clamp(-1.0, 1.0) * r.w as f32 * 5.0 / 11.0;
        Pen::new(c).rect(x - 2.0, cy - 16.0, 4.0, 32.0, if good { p.acc } else { p.acc2 }, 1.0, N_);
    }
    let s = if has { format!("{:+.0} CENTS \u{b7} {:.1} HZ", cents, mv(ctx, "HZ")) } else { "PLAY A STRING".into() };
    txt(c, &s, r.x + r.w / 2, r.y + r.h - 4, Face::C14, p.dim, 0, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_the_menu_rows() {
        use crate::app::App;
        let app = super::super::slide_test_app();
        let rows = app.slint_rows();
        assert_eq!(rows[C_INPUT].0, "Input");
        assert_eq!(rows[C_SCENE].0, "Scene");
        assert_eq!(rows[C_RIG].0, "Rig");
        assert_eq!(rows[C_MODEL].0, "Neural Model");
        assert_eq!(rows[C_IRA].0, "IR A");
        assert_eq!(rows[C_IRB].0, "IR B");
        for i in 0..NP {
            assert_eq!(rows[cp(i)].0, DEFS[i].label, "setting {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("amp-neural-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn the_curves_are_the_apps_formulas() {
        // the triode's negative side stops at 0.75, the positive at 1
        assert!((triode(-20.0) + 0.75).abs() < 1e-3 && (triode(20.0) - 1.0).abs() < 1e-3);
        // more Master drives the power stage harder; Sag lowers its ceiling
        assert!(power(1, 1.0, 0.0, 0.0, 0.3) > power(1, 0.0, 0.0, 0.0, 0.3));
        assert!(power(1, 1.0, 1.0, 1.0, 2.0) < power(1, 1.0, 1.0, 0.0, 2.0));
        assert!((power(2, 1.0, 1.0, 1.0, 50.0) - 0.3).abs() < 1e-3);
        // more Gain, a steeper first stage
        assert!(stage_gain(1, 1.0) > stage_gain(1, 0.0));
    }

    #[test]
    fn a_tap_selects_and_a_double_tap_restores() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("amp-neural-slide-dt-{}", std::process::id()));
        app.set_slide_dir(dir);
        let gain = |a: &super::super::AmpApp| a.slint_rows()[GAIN].1.clone();
        let x = crate::ui_kit::slide_kit::macro_x(0) as f32 + 26.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 38.0;
        let before = gain(&app);
        app.slint_pointer_wide(x, y, 0.0);
        app.tick(&crate::app::Input::default());
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        app.tick(&crate::app::Input::default());
        assert_eq!(gain(&app), before, "a tap only selects");
        let mut k2 = crate::app::Input::default();
        k2.knob2 = 4;
        app.tick(&k2);
        assert_ne!(gain(&app), before, "K2 turns the selected macro");
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.tick(&crate::app::Input::default());
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
            app.tick(&crate::app::Input::default());
        }
        assert_eq!(gain(&app), format!("{}%", DEFS[P_GAIN].default), "a double tap puts Gain back");
    }

    #[test]
    fn neural_model_has_no_fixed_curve() {
        let mk = |a: f32| Ctx {
            pal: LIGHT,
            label: vec![String::new(); 46],
            text: vec![String::new(); 46],
            norm: { let mut v = vec![0.5; 46]; v[AMP] = a; v },
            stepped: { let mut v = vec![false; 46]; v[AMP] = true; v },
            steps: { let mut v = vec![0; 46]; v[AMP] = 5; v },
            meters: vec![],
            lanes: vec![],
            curve: vec![],
            trace: vec![],
            secs: 0.0,
            lit: 0,
            preset: 0,
            status: String::new(),
            running: None,
        };
        let mut a = Canvas::new(W as usize, 432);
        let mut b = Canvas::new(W as usize, 432);
        curves(&mut a, &mk(0.25), CURVE, true);
        curves(&mut b, &mk(1.0), CURVE, true);
        assert!(a.px != b.px);
    }
}
