//! Prophet's slide, the "Tvilling" look (two rails side by side): HOME is the two oscillators as two rails, one wave
//! over the other. Where they run together the sound is plain, where they part it is thick, and the gap between them
//! opens with the filter envelope as the patch sounds. The pages to the right hold the Rev2's main controls, one family
//! each, on the layer being edited. Every value is a byte of the real patch (`spec`), so nothing here changes how the
//! instrument sounds; the full section lists stay on the panel and its menu.

use super::{spec, Patch, ProphetApp};
use crate::app::play_kit::PlayHost;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Live, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

const N_: Bl = Bl::Normal;

/// The slide's controls: a label and the patch byte (per layer, except Layer Mode and Split Point, which are global).
pub const CTRL: [(&str, usize); 49] = [
    ("Cutoff", 22),
    ("Resonance", 23),
    ("Env amount", 32),
    ("Osc mix", 14),
    ("Osc 1 shape", 4),
    ("Osc 2 shape", 5),
    ("Osc 2 freq", 1),
    ("Osc 2 fine", 3),
    ("Sub octave", 15),
    ("Noise", 16),
    ("Key amount", 24),
    ("Poles", 26),
    ("Audio mod", 25),
    ("F attack", 41),
    ("F decay", 44),
    ("F sustain", 47),
    ("F release", 50),
    ("A attack", 42),
    ("A decay", 45),
    ("A sustain", 48),
    ("A release", 51),
    ("LFO 1 rate", 53),
    ("LFO 1 shape", 57),
    ("LFO 1 amount", 61),
    ("LFO 1 dest", 65),
    ("Mod 1 source", 77),
    ("Mod 1 amount", 85),
    ("Mod 1 dest", 93),
    ("Wheel amount", 101),
    ("Wheel dest", 102),
    ("FX type", 115),
    ("FX on", 116),
    ("FX mix", 117),
    ("FX param 1", 118),
    ("FX param 2", 119),
    ("Key mode", 122),
    ("Unison", 123),
    ("Detune", 208),
    ("Glide on", 19),
    ("Glide", 8),
    ("Volume", 28),
    ("Arp on", 136),
    ("Arp mode", 132),
    ("Arp range", 133),
    ("Repeats", 134),
    ("BPM", 130),
    ("Divide", 131),
    ("Layer mode", 231),
    ("Split point", 232),
];
pub const CUTOFF: usize = 0;
pub const RESO: usize = 1;
pub const ENV_AMT: usize = 2;
pub const MIX: usize = 3;
pub const O1_SHAPE: usize = 4;
pub const O2_SHAPE: usize = 5;
pub const O2_FREQ: usize = 6;
pub const O2_FINE: usize = 7;
pub const SUB: usize = 8;
pub const NOISE: usize = 9;
pub const KEY_AMT: usize = 10;
pub const POLES: usize = 11;
pub const AUDIO_MOD: usize = 12;
pub const FA: usize = 13;
pub const FD: usize = 14;
pub const FS: usize = 15;
pub const FR: usize = 16;
pub const AA: usize = 17;
pub const AD: usize = 18;
pub const AS: usize = 19;
pub const AR: usize = 20;
pub const L_RATE: usize = 21;
pub const L_SHAPE: usize = 22;
pub const L_AMT: usize = 23;
pub const L_DEST: usize = 24;
pub const M_SRC: usize = 25;
pub const M_AMT: usize = 26;
pub const M_DEST: usize = 27;
pub const W_AMT: usize = 28;
pub const W_DEST: usize = 29;
pub const FX_SEL: usize = 30;
pub const FX_ON: usize = 31;
pub const FX_MIX: usize = 32;
pub const FX_P1: usize = 33;
pub const FX_P2: usize = 34;
pub const KEY_MODE: usize = 35;
pub const UNISON: usize = 36;
pub const DETUNE: usize = 37;
pub const GLIDE_ON: usize = 38;
pub const GLIDE: usize = 39;
pub const VOLUME: usize = 40;
pub const ARP_ON: usize = 41;
pub const ARP_MODE: usize = 42;
pub const ARP_RANGE: usize = 43;
pub const ARP_REP: usize = 44;
pub const BPM: usize = 45;
pub const DIVIDE: usize = 46;
pub const LAYER_MODE: usize = 47;
pub const SPLIT: usize = 48;
/// The slide's own two: the program in the bank, and the layer being edited.
pub const PROGRAM: usize = CTRL.len();
pub const LAYER: usize = CTRL.len() + 1;
pub const COUNT: usize = CTRL.len() + 2;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf0efea, fg: 0x1a1a18, dim: 0x706f6c, hair: 0xc9c9c4, acc: 0xb0401c, acc2: 0x1f4fa0, card: 0xdfded9, card2: 0xd4d3cf, chip: 0xdfded9, chip_t: 0x1a1a18, on: 0xb0401c, on_t: 0xf0efea, mid: 0x9a9a96, core: 0x1a1a18 };
pub const DARK: Pal = Pal { dark: true, bg: 0x121211, fg: 0xefeee8, dim: 0x979692, hair: 0x3a3a38, acc: 0xff8a5a, acc2: 0x6aa6ff, card: 0x242422, card2: 0x2f2f2d, chip: 0x242422, chip_t: 0xefeee8, on: 0xff8a5a, on_t: 0x121211, mid: 0x6a6a67, core: 0xefeee8 };

static PANELS: [Panel; 11] = [
    Panel { name: "PLAY", width: W },
    Panel { name: "OSC", width: W },
    Panel { name: "FILT", width: W },
    Panel { name: "ENV F", width: W },
    Panel { name: "ENV A", width: W },
    Panel { name: "LFO", width: W },
    Panel { name: "MOD", width: W },
    Panel { name: "FX", width: W },
    Panel { name: "VOICE", width: W },
    Panel { name: "ARP", width: W },
    Panel { name: "PROG", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 10] = [
    Page { name: "OSC", note: "The two rails: their shapes, how far the second sits from the first and how finely it is detuned, with the sub octave and noise under them.", ctrls: &[O1_SHAPE, O2_SHAPE, O2_FREQ, O2_FINE, SUB, NOISE], graph: g_osc },
    Page { name: "FILT", note: "The low-pass filter: where it opens, how it rings there, how much the keys and the envelope move it, and two or four poles.", ctrls: &[CUTOFF, RESO, ENV_AMT, KEY_AMT, AUDIO_MOD, POLES], graph: g_filter },
    Page { name: "ENV F", note: "The filter envelope. Its amount is on the filter page; here is how it opens, falls, holds and lets go.", ctrls: &[FA, FD, FS, FR], graph: g_env_f },
    Page { name: "ENV A", note: "The amplifier envelope: how each note starts, settles and fades after the key is let go.", ctrls: &[AA, AD, AS, AR, VOLUME], graph: g_env_a },
    Page { name: "LFO", note: "The first of the four LFOs: how fast, which shape, how deep and where it goes. The others are on the panel's menu.", ctrls: &[L_RATE, L_SHAPE, L_AMT, L_DEST], graph: g_lfo },
    Page { name: "MOD", note: "The first slot of the mod matrix, source to destination, and the mod wheel's own route.", ctrls: &[M_SRC, M_AMT, M_DEST, W_AMT, W_DEST], graph: g_mod },
    Page { name: "FX", note: "The effect after the voices: which one, on or off, how much of it, and its two settings.", ctrls: &[FX_SEL, FX_ON, FX_MIX, FX_P1, FX_P2], graph: g_fx },
    Page { name: "VOICE", note: "How keys take voices: the key mode, unison and its detune, and glide between notes.", ctrls: &[KEY_MODE, UNISON, DETUNE, GLIDE_ON, GLIDE], graph: g_voice },
    Page { name: "ARP", note: "The arpeggiator: on, its order, how many octaves, how often each note repeats, and the clock it runs on.", ctrls: &[ARP_ON, ARP_MODE, ARP_RANGE, ARP_REP, BPM, DIVIDE], graph: g_arp },
    Page { name: "PROG", note: "The program in the bank and the layer you edit. Layer mode stacks or splits A and B.", ctrls: &[PROGRAM, LAYER, LAYER_MODE, SPLIT], graph: g_prog },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Positions 0..1 of each byte's range (cutoff 0..164, env amount -127..+127 around 0.5, envelopes 0..127).
static PRESETS: [Preset; 6] = [
    pre!("OPEN", [(CUTOFF, 0.85), (RESO, 0.1), (ENV_AMT, 0.55), (FA, 0.0), (FD, 0.4), (FS, 0.8), (AA, 0.0), (AS, 1.0), (AR, 0.3)]),
    pre!("DARK", [(CUTOFF, 0.35), (RESO, 0.2), (ENV_AMT, 0.6), (FA, 0.1), (FD, 0.5), (FS, 0.3), (AS, 1.0), (AR, 0.35)]),
    pre!("PLUCK", [(CUTOFF, 0.3), (RESO, 0.35), (ENV_AMT, 0.85), (FA, 0.0), (FD, 0.35), (FS, 0.0), (FR, 0.3), (AA, 0.0), (AD, 0.45), (AS, 0.0), (AR, 0.3)]),
    pre!("PAD", [(CUTOFF, 0.5), (RESO, 0.15), (ENV_AMT, 0.65), (FA, 0.6), (FD, 0.6), (FS, 0.6), (FR, 0.7), (AA, 0.6), (AS, 0.9), (AR, 0.75)]),
    pre!("BRASS", [(CUTOFF, 0.4), (RESO, 0.1), (ENV_AMT, 0.8), (FA, 0.3), (FD, 0.45), (FS, 0.5), (AA, 0.15), (AS, 0.9), (AR, 0.3)]),
    pre!("SQUELCH", [(CUTOFF, 0.25), (RESO, 0.85), (ENV_AMT, 0.9), (FA, 0.0), (FD, 0.3), (FS, 0.1), (AA, 0.0), (AS, 0.8), (AR, 0.2)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "prophet-rev2",
    title: "REV2",
    sub: "TVILLING",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [CUTOFF, RESO, ENV_AMT, MIX, PROGRAM],
    presets: &PRESETS,
    pages: &PAGES,
};

// ------------------------------------------------------------------------------------------------ the adapter

/// The slide's view of the instrument: the patch bytes above, on the layer being edited, then program and layer.
pub struct SlideHost<'a>(pub &'a mut ProphetApp);

/// The patch byte of control `i` on layer `layer` (Layer Mode and Split Point are global).
pub fn offset(i: usize, layer: usize) -> Option<usize> {
    CTRL.get(i).map(|(_, o)| if *o == 231 || *o == 232 { *o } else { layer * 1024 + *o })
}

fn range(o: usize) -> (i32, i32) {
    (spec::minimum(o) as i32, spec::maximum(o) as i32)
}

impl SlideHost<'_> {
    fn set_byte(&mut self, o: usize, v: i32) {
        let (lo, hi) = range(o);
        let a = &mut *self.0;
        a.restore_compare();
        let _ = a.state.patch.set(o, v.clamp(lo, hi) as u8);
        a.publish();
    }
}

/// Read-only view of the controls (texts, positions), shared by the adapter and `instrument_settings`.
pub fn label(i: usize) -> String {
    match i {
        PROGRAM => "Program".into(),
        LAYER => "Edit layer".into(),
        _ => CTRL.get(i).map(|c| c.0.to_string()).unwrap_or_default(),
    }
}

pub fn value(a: &ProphetApp, i: usize) -> String {
    match i {
        PROGRAM => a.programs.get(a.program).map(|p| format!("{:03} {}", a.program + 1, p.patch.name(0).trim())).unwrap_or_default(),
        LAYER => if a.layer == 0 { "A".into() } else { "B".into() },
        _ => offset(i, a.layer).map(|o| spec::text(o, a.state.patch.data[o])).unwrap_or_default(),
    }
}

pub fn norm(a: &ProphetApp, i: usize) -> f32 {
    match i {
        PROGRAM => a.program as f32 / (a.programs.len().max(2) - 1) as f32,
        LAYER => a.layer as f32,
        _ => offset(i, a.layer).map_or(0.0, |o| {
            let (lo, hi) = range(o);
            (a.state.patch.data[o] as i32 - lo) as f32 / (hi - lo).max(1) as f32
        }),
    }
}

fn steps(a: &ProphetApp, i: usize) -> usize {
    match i {
        PROGRAM => a.programs.len(),
        LAYER => 2,
        _ => offset(i, 0).map_or(0, |o| {
            let (lo, hi) = range(o);
            let n = (hi - lo + 1).max(0) as usize;
            if n <= 24 || spec::parameter(o % 1024).is_some_and(|p| !p.choices.is_empty()) { n } else { 0 }
        }),
    }
}

impl PlayHost for SlideHost<'_> {
    fn kit_control_count(&self) -> usize {
        COUNT
    }
    fn kit_label(&self, i: usize) -> String {
        label(i)
    }
    fn kit_value(&self, i: usize) -> String {
        value(self.0, i)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        (i < COUNT).then(|| norm(self.0, i))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        steps(self.0, i) >= 2
    }
    fn kit_steps(&self, i: usize) -> usize {
        steps(self.0, i)
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        if delta == 0 {
            return;
        }
        match i {
            PROGRAM => {
                let n = self.0.programs.len() as i32;
                let to = (self.0.program as i32 + delta).rem_euclid(n.max(1)) as usize;
                self.0.load(to);
            }
            LAYER => self.0.layer = (self.0.layer as i32 + delta).clamp(0, 1) as usize,
            _ => {
                if let Some(o) = offset(i, self.0.layer) {
                    let v = self.0.state.patch.data[o] as i32 + delta;
                    self.set_byte(o, v);
                }
            }
        }
    }
    fn kit_reset(&mut self, i: usize) {
        match i {
            PROGRAM => self.0.load(0),
            LAYER => self.0.layer = 0,
            _ => {
                if let Some(o) = offset(i, self.0.layer) {
                    self.set_byte(o, Patch::default().data[o] as i32);
                }
            }
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match i {
            PROGRAM => {
                let n = self.0.programs.len().max(1);
                let to = (v * (n - 1) as f32).round() as usize;
                if to != self.0.program {
                    self.0.load(to.min(n - 1));
                }
            }
            LAYER => self.0.layer = (v >= 0.5) as usize,
            _ => {
                if let Some(o) = offset(i, self.0.layer) {
                    let (lo, hi) = range(o);
                    self.set_byte(o, lo + (v * (hi - lo) as f32).round() as i32);
                }
            }
        }
    }
}

/// One cycle (`n` samples) of an oscillator byte's shape: off, saw, saw + triangle, triangle, pulse.
fn osc(shape: u8, ph: f32, pw: f32) -> f32 {
    match shape {
        1 => 1.0 - 2.0 * ph,
        2 => (1.0 - 2.0 * ph) * 0.5 + (1.0 - 4.0 * (ph - 0.5).abs()) * 0.5,
        3 => 1.0 - 4.0 * (ph - 0.5).abs(),
        4 => if ph < pw { 1.0 } else { -1.0 },
        _ => 0.0,
    }
}

/// What the pictures read besides the controls: the two rails (one wave each, from the patch), the output, the level,
/// the notes held, the program's place and whether it has been edited.
pub fn live(a: &ProphetApp) -> Live {
    let b = a.layer * 1024;
    let d = &a.state.patch.data;
    let ratio = 2f32.powf((d[b + 1] as f32 - d[b] as f32) / 12.0).clamp(0.25, 8.0);
    let pw = |o: usize| 0.5 - d[b + o] as f32 / 99.0 * 0.45;
    let n = 240;
    let r1: Vec<f32> = (0..n).map(|i| osc(d[b + 4], (i as f32 / n as f32 * 2.0) % 1.0, pw(6))).collect();
    let r2: Vec<f32> = (0..n).map(|i| osc(d[b + 5], (i as f32 / n as f32 * 2.0 * ratio) % 1.0, pw(7))).collect();
    let trace: Vec<f32> = a.shared.output.lock().map(|data| {
        let stride = (data.len() / 240).max(1);
        data.iter().step_by(stride).take(240).map(|v| v.clamp(-1.0, 1.0)).collect()
    }).unwrap_or_default();
    let held = a.state.notes.iter().filter(|v| **v > 0).count() as f32;
    let peak = a.shared.peak.get().clamp(0.0, 1.0);
    let meters = vec![
        ("Peak".to_string(), peak),
        ("Held".to_string(), held),
        ("Voices".to_string(), a.state.voices as f32),
        ("Edited".to_string(), a.dirty() as u8 as f32),
        ("Program".to_string(), a.program as f32 + 1.0),
        ("Running".to_string(), a.state.playing as u8 as f32),
    ];
    Live { meters, lanes: vec![r1, r2], trace, running: Some(a.state.playing), ..Default::default() }
}

// ------------------------------------------------------------------------------------------------ the pictures

/// The env amount as -1..1 (its byte runs -127..+127).
fn env_amt(ctx: &Ctx) -> f32 {
    ctx.n(ENV_AMT) * 2.0 - 1.0
}

/// HOME's rails box.
pub const RAILS: Rect = Rect::new(24, 100, 500, 158);

fn rail(c: &mut Canvas, lane: &[f32], r: Rect, cy: f32, amp: f32, col: u32) {
    if lane.len() < 2 {
        Pen::new(c).line(r.x as f32, cy, (r.x + r.w) as f32, cy, 2.5, col, 1.0, N_);
        return;
    }
    let n = lane.len();
    let pts: Vec<(f32, f32)> = lane.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, cy - v * amp)).collect();
    Pen::new(c).polyline(&pts, 2.5, col, 1.0);
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let r = RAILS;
    let cy = r.y as f32 + r.h as f32 / 2.0;
    // the gap: the filter envelope's reach, opening with what sounds now
    let level = ctx.meter("Peak").clamp(0.0, 1.0).sqrt();
    let gap = 8.0 + env_amt(ctx).abs() * (8.0 + 26.0 * level);
    Pen::new(c).line(r.x as f32, cy, (r.x + r.w) as f32, cy, 1.0, p.hair, 1.0, N_);
    let empty = Vec::new();
    rail(c, ctx.lanes.first().unwrap_or(&empty), r, cy - gap, 26.0, p.acc);
    rail(c, ctx.lanes.get(1).unwrap_or(&empty), r, cy + gap, 26.0 * (1.0 - ctx.n(MIX) * 0.0).max(0.2), p.fg);
    // the mix: how much of each rail is heard, as two ticks at the left
    Pen::new(c).rect(r.x as f32 - 10.0, cy - gap - 3.0, 4.0, 6.0 + (1.0 - ctx.n(MIX)) * 20.0, p.acc, 1.0, N_);
    Pen::new(c).rect(r.x as f32 - 10.0, cy + gap - 3.0, 4.0, 6.0 + ctx.n(MIX) * 20.0, p.fg, 1.0, N_);
    // the readings
    let rx = 548;
    let name = ctx.t(PROGRAM).to_string();
    let (num, title) = name.split_once(' ').unwrap_or(("", name.as_str()));
    txt(c, &crate::ui_kit::elide(&title.to_uppercase(), Face::C24, 0.0, 228), rx, 136, Face::C24, p.fg, -1, 0.0);
    txt(c, &format!("{num}  \u{b7}  LAYER {}", ctx.t(LAYER)), rx, 160, Face::M14, p.dim, -1, 0.4);
    txt(c, &format!("{} VOICES \u{b7} {} HELD", ctx.meter("Voices") as i32, ctx.meter("Held") as i32), rx, 182, Face::M14, p.dim, -1, 0.4);
    txt(c, &format!("{} / {}", ctx.t(O1_SHAPE).to_uppercase(), ctx.t(O2_SHAPE).to_uppercase()), rx, 210, Face::S14, p.fg, -1, 0.5);
    let state = if ctx.meter("Edited") > 0.5 { "EDITED" } else if ctx.meter("Held") > 0.5 { "PLAYING" } else { "PADS PLAY" };
    txt(c, state, rx, 240, Face::S14, if ctx.meter("Edited") > 0.5 { p.acc } else { p.dim }, -1, 0.6);
}

fn g_osc(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let empty = Vec::new();
    let a = Rect::new(r.x, r.y + 4, r.w, r.h - 28);
    let q = a.h as f32 / 4.0;
    rail(c, ctx.lanes.first().unwrap_or(&empty), a, a.y as f32 + q, q * 0.8, p.acc);
    rail(c, ctx.lanes.get(1).unwrap_or(&empty), a, a.y as f32 + 3.0 * q, q * 0.8, p.fg);
    cap(c, ctx, &format!("OSC 2 {}", ctx.t(O2_FREQ)), r.x, r.y + r.h - 4);
}

/// A low-pass magnitude, 0..1 across `u` (0..1, log frequency), at cutoff `fc` (0..1) and resonance `q` (0..1).
fn lowpass(u: f32, fc: f32, q: f32, four: bool) -> f32 {
    let x = (u - fc) * 9.0;
    let peak = q * 0.5 * (-(x * x) * 1.5).exp();
    let slope = if four { 2.0 } else { 1.0 };
    let roll = 1.0 / (1.0 + (x.max(0.0) * slope).powi(2));
    (roll * 0.7 + peak).clamp(0.0, 1.0)
}

fn g_filter(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let a = Rect::new(r.x, r.y + 8, r.w, r.h - 36);
    grid(c, ctx, a, 6, 3);
    let (fc, q, four) = (ctx.n(CUTOFF), ctx.n(RESO), ctx.step(POLES) == 1);
    let reach = (fc + env_amt(ctx) * 0.4).clamp(0.0, 1.0);
    plot(c, a, 80, 1.5, p.dim, |u| lowpass(u, reach, q, four));
    fill_under(c, a, 80, p.acc, 0.18, |u| lowpass(u, fc, q, four));
    plot(c, a, 80, 2.5, p.acc, |u| lowpass(u, fc, q, four));
    cap(c, ctx, &format!("{} \u{b7} {}", ctx.t(CUTOFF), ctx.t(POLES).to_uppercase()), r.x, r.y + r.h - 4);
}

fn adsr(c: &mut Canvas, ctx: &Ctx, r: Rect, ids: [usize; 4], col: u32) {
    let p = &ctx.pal;
    let a = Rect::new(r.x, r.y + 10, r.w, r.h - 38);
    let (at, de, su, re) = (ctx.n(ids[0]), ctx.n(ids[1]), ctx.n(ids[2]), ctx.n(ids[3]));
    let seg = a.w as f32 / 4.2;
    let (x0, b, t) = (a.x as f32, (a.y + a.h) as f32, a.y as f32);
    let sy = b - su * a.h as f32;
    let xa = x0 + 4.0 + at * seg;
    let xd = xa + 4.0 + de * seg;
    let xs = xd + seg * 0.8;
    let xr = xs + 4.0 + re * seg;
    let pts = vec![(x0, b), (xa, t), (xd, sy), (xs, sy), (xr, b)];
    let mut fill = pts.clone();
    fill.push((x0, b));
    Pen::new(c).poly(&fill, col, 0.15);
    Pen::new(c).polyline(&pts, 2.5, col, 1.0);
    Pen::new(c).rect(a.x as f32, b, a.w as f32, 1.0, p.hair, 1.0, N_);
}

fn g_env_f(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    adsr(c, ctx, r, [FA, FD, FS, FR], ctx.pal.acc);
    cap(c, ctx, &format!("AMOUNT {}", ctx.t(ENV_AMT)), r.x, r.y + r.h - 4);
}

fn g_env_a(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    adsr(c, ctx, r, [AA, AD, AS, AR], ctx.pal.fg);
    cap(c, ctx, &format!("VOLUME {}", ctx.t(VOLUME)), r.x, r.y + r.h - 4);
}

fn g_lfo(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let a = Rect::new(r.x, r.y + 8, r.w, r.h - 36);
    let cycles = 1.0 + ctx.n(L_RATE) * 7.0;
    let depth = 0.1 + ctx.n(L_AMT) * 0.9;
    let shape = ctx.step(L_SHAPE);
    Pen::new(c).rect(a.x as f32, (a.y + a.h / 2) as f32, a.w as f32, 1.0, p.hair, 1.0, N_);
    plot(c, a, 160, 2.5, p.acc, |u| {
        let ph = (u * cycles) % 1.0;
        let v = match shape {
            0 => 1.0 - 4.0 * (ph - 0.5).abs(),
            1 => 2.0 * ph - 1.0,
            2 => 1.0 - 2.0 * ph,
            3 => if ph < 0.5 { 1.0 } else { -1.0 },
            _ => hs((u * cycles).floor()) * 2.0 - 1.0,
        };
        0.5 + v * 0.5 * depth
    });
    cap(c, ctx, &format!("TO {}", ctx.t(L_DEST).to_uppercase()), r.x, r.y + r.h - 4);
}

fn route(c: &mut Canvas, ctx: &Ctx, r: Rect, y1: f32, y2: f32, amt: f32, col: u32) {
    let (x0, x1) = (r.x as f32 + 10.0, (r.x + r.w) as f32 - 10.0);
    let pts: Vec<(f32, f32)> = (0..=24).map(|k| {
        let t = k as f32 / 24.0;
        let s = t * t * (3.0 - 2.0 * t);
        (x0 + t * (x1 - x0), y1 + (y2 - y1) * s)
    }).collect();
    Pen::new(c).polyline(&pts, 1.5 + amt * 7.0, col, if amt > 0.01 { 1.0 } else { 0.3 });
    let _ = ctx;
}

fn g_mod(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let a = Rect::new(r.x, r.y + 6, r.w, r.h - 34);
    Pen::new(c).rect(a.x as f32, a.y as f32, 4.0, a.h as f32, p.fg, 1.0, N_);
    Pen::new(c).rect((a.x + a.w) as f32 - 4.0, a.y as f32, 4.0, a.h as f32, p.fg, 1.0, N_);
    let y = |n: f32| a.y as f32 + 10.0 + n * (a.h as f32 - 20.0);
    let amt = |i: usize| (ctx.n(i) * 2.0 - 1.0).abs();
    route(c, ctx, a, y(ctx.n(M_SRC)), y(ctx.n(M_DEST)), amt(M_AMT), p.acc);
    route(c, ctx, a, y(0.05), y(ctx.n(W_DEST)), amt(W_AMT), p.fg);
    cap(c, ctx, &format!("{} \u{b7} {}", ctx.t(M_SRC), ctx.t(M_DEST)), r.x, r.y + r.h - 4);
}

fn g_fx(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let a = Rect::new(r.x, r.y + 30, r.w, r.h - 64);
    let mid = (a.y + a.h / 2) as f32;
    Pen::new(c).rect(a.x as f32, mid, a.w as f32, 1.0, p.hair, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let top = ctx.trace.iter().fold(0.05f32, |m, v| m.max(v.abs()));
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (a.x as f32 + i as f32 / (n - 1) as f32 * a.w as f32, mid - v / top * a.h as f32 * 0.45)).collect();
        Pen::new(c).polyline(&pts, 2.0, p.acc, 1.0);
    }
    let on = ctx.step(FX_ON) == 1;
    txt(c, &ctx.t(FX_SEL).to_uppercase(), r.x, r.y + 18, Face::S14, if on { p.fg } else { p.dim }, -1, 0.5);
    Pen::new(c).rect(r.x as f32, (r.y + r.h - 22) as f32, r.w as f32 * ctx.n(FX_MIX), 4.0, if on { p.acc } else { p.hair }, 1.0, N_);
    cap(c, ctx, if on { "MIX" } else { "OFF" }, r.x, r.y + r.h - 4);
}

fn g_voice(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // sixteen lamps in two rows; unison stacks them on the held note, detune spreads it
    let held = ctx.meter("Held") as usize;
    let voices = (ctx.meter("Voices") as usize).clamp(1, 16);
    let uni = ctx.step(UNISON) == 1;
    for i in 0..16 {
        let (cx, cy) = (r.x as f32 + 14.0 + (i % 8) as f32 * (r.w as f32 - 28.0) / 7.0, r.y as f32 + 24.0 + (i / 8) as f32 * 34.0);
        let lit = i < voices && (if uni { held > 0 } else { i < held });
        Pen::new(c).ring(cx, cy, 9.0, 2.0, if i < voices { p.fg } else { p.hair }, 1.0, N_);
        if lit {
            Pen::new(c).disc(cx, cy, 6.0, p.acc, 1.0, N_);
        }
    }
    let base = (r.y + r.h - 34) as f32;
    let spread = if uni { ctx.n(DETUNE) * 30.0 } else { 0.0 };
    for k in 0..5 {
        let dx = (k as f32 - 2.0) * spread / 2.0;
        let x = r.x as f32 + r.w as f32 / 2.0 + dx;
        Pen::new(c).line(x, base - 36.0, x, base, 2.0, if k == 2 { p.acc } else { p.dim }, if uni || k == 2 { 1.0 } else { 0.0 }, N_);
    }
    cap(c, ctx, &ctx.t(KEY_MODE).to_uppercase(), r.x, r.y + r.h - 4);
}

fn g_arp(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let on = ctx.step(ARP_ON) == 1;
    let range = 1 + ctx.step(ARP_RANGE);
    let reps = 1 + ctx.step(ARP_REP);
    let mode = ctx.step(ARP_MODE);
    let chord = [0usize, 1, 2];
    let mut seq: Vec<usize> = Vec::new();
    for o in 0..range {
        for n in chord {
            seq.push(o * 3 + n);
        }
    }
    match mode {
        1 => seq.reverse(),
        2 => {
            let mut down: Vec<usize> = seq.iter().rev().skip(1).copied().collect();
            down.pop();
            seq.extend(down);
        }
        3 => seq = (0..seq.len()).map(|i| (hs(i as f32 * 3.1) * (range * 3) as f32) as usize).collect(),
        _ => {}
    }
    let steps: Vec<usize> = seq.iter().flat_map(|n| std::iter::repeat(*n).take(reps)).take(16).collect();
    let top = (range * 3) as f32;
    let a = Rect::new(r.x, r.y + 8, r.w, r.h - 36);
    let cw = a.w as f32 / 16.0;
    for (i, n) in steps.iter().enumerate() {
        let h = 6.0 + (*n as f32 + 1.0) / top * (a.h as f32 - 10.0);
        Pen::new(c).rect(a.x as f32 + i as f32 * cw + 1.5, (a.y + a.h) as f32 - h, cw - 3.0, h, if on { p.acc } else { p.dim }, 1.0, N_);
    }
    cap(c, ctx, &format!("{} BPM \u{b7} {}", ctx.t(BPM), ctx.t(DIVIDE)), r.x, r.y + r.h - 4);
}

fn g_prog(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let name = ctx.t(PROGRAM).to_string();
    let (num, title) = name.split_once(' ').unwrap_or(("", name.as_str()));
    txt(c, num, r.x, r.y + 60, Face::C24, p.fg, -1, 2.0);
    txt(c, &crate::ui_kit::elide(&title.to_uppercase(), Face::S14, 0.5, r.w), r.x, r.y + 86, Face::S14, p.fg, -1, 0.5);
    for (k, l) in ["A", "B"].iter().enumerate() {
        let x = r.x as f32 + k as f32 * 46.0;
        let on = ctx.t(LAYER) == *l;
        Pen::new(c).rect(x, (r.y + 104) as f32, 40.0, 26.0, if on { p.acc } else { p.chip }, 1.0, N_);
        txt(c, l, x as i32 + 20, r.y + 123, Face::S14, if on { p.on_t } else { p.chip_t }, 0, 0.0);
    }
    cap(c, ctx, &ctx.t(LAYER_MODE).to_uppercase(), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    #[test]
    fn the_controls_are_the_patch_bytes_they_name() {
        for (i, (l, o)) in CTRL.iter().enumerate() {
            assert!(spec::parameter(*o).is_some(), "{l} ({i}) is a patch byte");
        }
        let a = slide_test_app();
        assert_eq!(a.instrument_settings().len(), COUNT);
        assert_eq!(a.instrument_settings()[CUTOFF].label, "Cutoff");
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        let mut app = slide_test_app();
        let dir = std::env::temp_dir().join(format!("prophet-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_slider_writes_the_byte_on_the_edited_layer_and_a_double_tap_puts_it_back() {
        let mut a = slide_test_app();
        a.layer = 1;
        SlideHost(&mut a).kit_set_norm(CUTOFF, 1.0);
        assert_eq!(a.state.patch.data[1024 + 22], 164);
        SlideHost(&mut a).kit_reset(CUTOFF);
        assert_eq!(a.state.patch.data[1024 + 22], Patch::default().data[1024 + 22]);
        SlideHost(&mut a).kit_set_norm(LAYER, 0.0);
        assert_eq!(a.layer, 0);
        SlideHost(&mut a).kit_edit(PROGRAM, 1);
        assert_eq!(a.program, 1);
    }

    #[test]
    fn the_rails_part_with_the_envelope() {
        let a = slide_test_app();
        let mk = |env: f32| {
            let s = crate::ui_kit::slide_kit::Slide::new(&SPEC);
            let mut ctx = s.ctx(&SlideHost(&mut slide_test_app()), live(&a));
            ctx.norm[ENV_AMT] = env;
            ctx.meters.retain(|m| m.0 != "Peak");
            ctx.meters.push(("Peak".into(), 1.0));
            let mut cv = Canvas::new(W as usize, 432);
            hero(&mut cv, &ctx, HERO);
            cv.px
        };
        assert!(mk(0.5) != mk(1.0), "a wider envelope parts the rails");
    }

    pub fn slide_test_app() -> ProphetApp {
        super::super::slide_test_app()
    }
}
