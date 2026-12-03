//! June-60's slide, the "Snitt" look: HOME is a section drawing through the sound, the output wave drawn as a cut
//! surface (filled, outlined, hatched along its base), so closing the filter rounds its edges off. The presets load
//! six of the twelve patches; DCO, PULSE, FILTER, ENV, LFO, AMP and HANDS hold the rest of the panel. The settings
//! are `june60.rs`'s own; nothing here changes the sound.

use super::*;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::TAU;

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1efe9, fg: 0x1f1e1c, dim: 0x73726e, hair: 0xcbc9c4, acc: 0xc23a14, acc2: 0x2a4b8d, card: 0xe0ded9, card2: 0xd4d2cc, chip: 0xe0ded9, chip_t: 0x1f1e1c, on: 0xc23a14, on_t: 0xf1efe9, mid: 0x92918d, core: 0x1f1e1c };
pub const DARK: Pal = Pal { dark: true, bg: 0x151514, fg: 0xf0eee8, dim: 0x989793, hair: 0x3c3c3a, acc: 0xff6a3c, acc2: 0x7aa0e8, card: 0x272625, card2: 0x343332, chip: 0x272625, chip_t: 0xf0eee8, on: 0xff6a3c, on_t: 0x151514, mid: 0x787773, core: 0xf0eee8 };

static PANELS: [Panel; 8] = [
    Panel { name: "PLAY", width: W },
    Panel { name: "DCO", width: W },
    Panel { name: "PULSE", width: W },
    Panel { name: "FILTER", width: W },
    Panel { name: "ENV", width: W },
    Panel { name: "LFO", width: W },
    Panel { name: "AMP", width: W },
    Panel { name: "HANDS", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 7] = [
    Page { name: "DCO", note: "The oscillator's four sources, mixed: saw, pulse, the sub an octave down, and noise.", ctrls: &[C_SAW, C_PULSE, C_SUB, C_NOISE], graph: g_dco },
    Page { name: "PULSE", note: "The pulse's width and who moves it (the slider, or the LFO), the footage and the octave.", ctrls: &[C_PWM, C_PWM_MODE, C_RANGE, C_OCTAVE], graph: g_pulse },
    Page { name: "FILTER", note: "The high-pass, then how far the envelope opens the low-pass, which way, and how much the key follows it. Cutoff and resonance are on PLAY.", ctrls: &[C_HPF, C_ENV, C_ENV_POL, C_KYBD, C_CUTOFF, C_RES], graph: g_filter },
    Page { name: "ENV", note: "The one envelope: attack, decay, sustain, release. It drives the filter, and the VCA when AMP says ENV.", ctrls: &[C_ATTACK, C_DECAY, C_SUSTAIN, C_RELEASE], graph: g_env },
    Page { name: "LFO", note: "The LFO's rate and fade-in delay, and how much it moves the pitch and the filter.", ctrls: &[C_LFO_RATE, C_LFO_DELAY, C_LFO_DCO, C_LFO_VCF], graph: g_lfo },
    Page { name: "AMP", note: "Gate or envelope, the level, six voices or one stack of all six, and the glide between notes.", ctrls: &[C_VCA, C_LEVEL, C_VOICES, C_PORTA], graph: g_amp },
    Page { name: "HANDS", note: "The bender (the stick across) and the mod wheel (the stick up), here to set by hand.", ctrls: &[C_BEND, C_MOD], graph: g_hands },
];

const fn patch(i: usize) -> f32 {
    i as f32 / 11.0
}
static PRESETS: [Preset; 6] = [
    Preset { name: "BRASS", vals: &[(C_PRESET, patch(1))] },
    Preset { name: "STRINGS", vals: &[(C_PRESET, patch(2))] },
    Preset { name: "WARM PAD", vals: &[(C_PRESET, patch(3))] },
    Preset { name: "SUB BASS", vals: &[(C_PRESET, patch(4))] },
    Preset { name: "PLUCK", vals: &[(C_PRESET, patch(5))] },
    Preset { name: "SWEEP", vals: &[(C_PRESET, patch(9))] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "june60",
    title: "JUNE-60",
    sub: "SNITT",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [C_PRESET, C_CUTOFF, C_RES, C_ENV, C_CHORUS],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The section: the wave in `r` filled down to the base, outlined, and the base hatched.
fn section(c: &mut Canvas, ctx: &Ctx, r: Rect, w: &[f32], amp: f32) {
    let p = &ctx.pal;
    let by = (r.y + r.h) as f32;
    let cy = r.y as f32 + r.h as f32 * 0.45;
    let n = w.len().max(2);
    let mut q: Vec<(f32, f32)> = (0..n).map(|i| {
        let v = w.get(i).copied().unwrap_or(0.0).clamp(-1.0, 1.0);
        (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, cy - v * amp)
    }).collect();
    let line = q.clone();
    q.push(((r.x + r.w) as f32, by));
    q.push((r.x as f32, by));
    Pen::new(c).poly(&q, p.card, 1.0);
    let mut pen = Pen::new(c);
    pen.polyline(&line, 2.5, p.fg, 1.0);
    pen.line(r.x as f32, by - 1.0, (r.x + r.w) as f32, by - 1.0, 2.5, p.fg, 1.0, N_);
    let mut x = r.x as f32 + 12.0;
    while x + 14.0 < (r.x + r.w) as f32 {
        pen.line(x, by - 4.0, x + 14.0, by - 18.0, 1.0, p.dim, 1.0, N_);
        x += 24.0;
    }
}

/// The wave to draw: the output, or (silent) one cycle of the mix the panel sets, so the section is never empty.
fn wave(ctx: &Ctx) -> Vec<f32> {
    if ctx.trace.iter().any(|v| v.abs() > 1e-3) {
        let top = ctx.trace.iter().fold(1e-3f32, |m, v| m.max(v.abs()));
        return ctx.trace.iter().map(|v| v / top).collect();
    }
    let (saw, pul, sub) = (ctx.n(C_SAW), ctx.n(C_PULSE), ctx.n(C_SUB));
    let pw = 0.5 + ctx.n(C_PWM) * 0.45;
    let soft = 1.0 - ctx.n(C_CUTOFF);
    let mut prev = 0.0;
    let raw: Vec<f32> = (0..240).map(|i| {
        let ph = (i as f32 / 240.0 * 2.0).fract();
        let v = saw * (1.0 - 2.0 * ph) + pul * if ph < pw { 1.0 } else { -1.0 } + sub * if (i as f32 / 240.0) < 0.5 { 1.0 } else { -1.0 };
        prev += (v - prev) * (1.0 - soft * 0.93);
        prev
    }).collect();
    let top = raw.iter().fold(1e-3f32, |m, v| m.max(v.abs()));
    raw.iter().map(|v| v / top).collect()
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    section(c, ctx, Rect::new(r.x + 4, r.y + 8, 500, r.h - 12), &wave(ctx), 56.0);
    let x = r.x + 528;
    Pen::new(c).rect(x as f32 - 12.0, r.y as f32 + 4.0, 1.0, r.h as f32 - 8.0, p.hair, 1.0, N_);
    txt(c, &ui_kit::elide(&ctx.t(C_PRESET).to_uppercase(), Face::C24, 1.0, 220), x, r.y + 34, Face::C24, p.acc, -1, 1.0);
    txt(c, &format!("CUTOFF {}  RES {}", ctx.t(C_CUTOFF), ctx.t(C_RES)), x, r.y + 62, Face::M14, p.fg, -1, 0.3);
    txt(c, &format!("CHORUS {}  \u{b7}  {}", ctx.t(C_CHORUS), ctx.t(C_VOICES)), x, r.y + 84, Face::M14, p.dim, -1, 0.3);
    let voices = (ctx.meter("voices") * 6.0).round() as usize;
    for k in 0..6 {
        let on = k < voices;
        Pen::new(c).rect((x + k as i32 * 22) as f32, (r.y + 100) as f32, 16.0, 16.0, if on { p.acc } else { p.card2 }, 1.0, N_);
    }
    txt(c, "VOICES", x + 136, r.y + 114, Face::C14, p.dim, -1, 0.5);
    let peak = ctx.meter("peak").clamp(0.0, 1.0);
    let db = if peak > 1e-4 { 20.0 * peak.log10() } else { -60.0 };
    let lvl = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
    Pen::new(c).rect(x as f32, (r.y + r.h - 22) as f32, 220.0, 6.0, p.card2, 1.0, N_);
    Pen::new(c).rect(x as f32, (r.y + r.h - 22) as f32, 220.0 * lvl, 6.0, p.acc, 1.0, N_);
    txt(c, &format!("{db:.1} dB"), x + 220, r.y + r.h - 2, Face::M14, p.dim, 1, 0.0);
}

fn g_dco(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let by = (r.y + r.h - 26) as f32;
    let hmax = (r.h - 40) as f32;
    for (k, (name, i)) in [("SAW", C_SAW), ("PUL", C_PULSE), ("SUB", C_SUB), ("NOI", C_NOISE)].into_iter().enumerate() {
        let x = r.x as f32 + k as f32 * 53.0;
        let h = ctx.n(i) * hmax;
        Pen::new(c).rect(x, by - hmax, 44.0, hmax, p.card, 1.0, N_);
        Pen::new(c).rect(x, by - h, 44.0, h, if k == 0 { p.acc } else { p.fg }, 1.0, N_);
        txt(c, name, x as i32 + 22, by as i32 + 18, Face::C14, p.dim, 0, 0.5);
    }
}

fn g_pulse(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let lfo = ctx.step(C_PWM_MODE) == 1;
    let pw = 0.5 + ctx.n(C_PWM) * 0.45 * if lfo { (ctx.secs * 2.0).sin() * 0.5 + 0.5 } else { 1.0 };
    let (top, bot) = ((r.y + 30) as f32, (r.y + 110) as f32);
    let mut q = Vec::new();
    for k in 0..3 {
        let x0 = r.x as f32 + k as f32 * r.w as f32 / 3.0;
        let x1 = x0 + pw * r.w as f32 / 3.0;
        let x2 = x0 + r.w as f32 / 3.0;
        q.extend_from_slice(&[(x0, bot), (x0, top), (x1, top), (x1, bot), (x2, bot)]);
    }
    Pen::new(c).polyline(&q, 2.5, p.acc, 1.0);
    cap(c, ctx, &format!("WIDTH {:.0}% \u{b7} {} \u{b7} {}", pw * 100.0, ctx.t(C_RANGE), ctx.t(C_PWM_MODE)), r.x, r.y + r.h - 4);
}

fn g_filter(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 40);
    grid(c, ctx, area, 4, 2);
    let fc = ctx.n(C_CUTOFF);
    let q = ctx.n(C_RES);
    let hp = [0.0, 0.0, 0.18, 0.32][ctx.step(C_HPF).min(3)];
    let boost = ctx.step(C_HPF) == 0;
    plot(c, area, 120, 2.5, p.acc, |u| {
        let d = u - fc;
        let lp = if d < 0.0 { 0.7 } else { 0.7 - d * 2.4 };
        let peak = q * 0.3 * (-(d * d) / 0.002).exp();
        let hpf = if u < hp { 1.0 - (hp - u) * 5.0 } else { 1.0 };
        let low = if boost && u < 0.12 { 0.08 } else { 0.0 };
        ((lp + peak + low) * hpf.max(0.0)).max(0.0)
    });
    cap(c, ctx, &format!("HPF {} \u{b7} ENV {}", ctx.t(C_HPF), ctx.t(C_ENV)), r.x, r.y + r.h - 4);
}

fn g_env(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 40);
    let (a, d, s, rl) = (ctx.n(C_ATTACK), ctx.n(C_DECAY), ctx.n(C_SUSTAIN), ctx.n(C_RELEASE));
    let tot = a + d + 0.5 + rl + 0.01;
    let w = area.w as f32;
    let (x0, by, top) = (area.x as f32, (area.y + area.h) as f32, area.y as f32);
    let ya = |v: f32| by - v * (by - top);
    let xa = x0 + a / tot * w;
    let xd = xa + d / tot * w;
    let xs = xd + 0.5 / tot * w;
    let pts = [(x0, by), (xa, top), (xd, ya(s)), (xs, ya(s)), (x0 + w, by)];
    let mut fill = pts.to_vec();
    fill.push((x0, by));
    Pen::new(c).poly(&fill, p.card, 1.0);
    Pen::new(c).polyline(&pts, 2.5, p.fg, 1.0);
    Pen::new(c).rect(x0, by, w, 1.0, p.hair, 1.0, N_);
    cap(c, ctx, "A D S R", r.x, r.y + r.h - 4);
}

fn g_lfo(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 40);
    let hz = 0.2 * 150.0f32.powf(ctx.n(C_LFO_RATE));
    let cycles = (hz * 0.6).clamp(0.5, 12.0);
    let dly = ctx.n(C_LFO_DELAY);
    Pen::new(c).rect(area.x as f32, (area.y + area.h / 2) as f32, area.w as f32, 1.0, p.hair, 1.0, N_);
    plot(c, area, 160, 2.5, p.acc, |u| {
        let fade = if dly <= 0.0 { 1.0 } else { (u / dly.max(0.01)).min(1.0) };
        0.5 + 0.45 * fade * (u * cycles * TAU).sin()
    });
    cap(c, ctx, &format!("{} \u{b7} PITCH {} \u{b7} VCF {}", ctx.t(C_LFO_RATE), ctx.t(C_LFO_DCO), ctx.t(C_LFO_VCF)), r.x, r.y + r.h - 4);
}

fn g_amp(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    section(c, ctx, Rect::new(r.x, r.y + 8, r.w, r.h - 40), &wave(ctx), 40.0 * ctx.n(C_LEVEL).max(0.1));
    cap(c, ctx, &format!("{} \u{b7} {}", ctx.t(C_VCA), ctx.t(C_VOICES)), r.x, r.y + r.h - 4);
}

fn g_hands(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let cx = (r.x + 70) as f32;
    let cy = (r.y + 80) as f32;
    // the bender: a lever swung left and right
    let a = (ctx.n(C_BEND) - 0.5) * 1.6;
    Pen::new(c).ring(cx, cy, 50.0, 1.5, p.hair, 1.0, N_);
    Pen::new(c).line(cx, cy, cx + a.sin() * 50.0, cy - a.cos() * 50.0, 4.0, p.acc, 1.0, N_);
    Pen::new(c).disc(cx, cy, 5.0, p.fg, 1.0, N_);
    // the wheel: a bar that fills
    let x = (r.x + 160) as f32;
    let h = 110.0;
    Pen::new(c).rect(x, cy - 55.0, 36.0, h, p.card, 1.0, N_);
    Pen::new(c).rect(x, cy + 55.0 - h * ctx.n(C_MOD), 36.0, h * ctx.n(C_MOD), p.fg, 1.0, N_);
    cap(c, ctx, &format!("BEND {} \u{b7} MOD {}", ctx.t(C_BEND), ctx.t(C_MOD)), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_june60s_own_controls() {
        for (i, n) in [(C_PRESET, "Patch"), (C_CUTOFF, "Cutoff"), (C_RES, "Resonance"), (C_CHORUS, "Chorus"), (C_PWM_MODE, "PW Mode"), (C_OCTAVE, "Octave")] {
            assert_eq!(CTLS[i].name, n);
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("june60-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_preset_loads_its_patch_and_a_double_tap_resets_a_macro() {
        use crate::app::{App, Input};
        use crate::ui_kit::slide_kit::{macro_x, preset_rect, MACRO_Y};
        let mut app = super::super::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("june60-slide-b-{}", std::process::id())));
        let tap = |app: &mut June60App, x: f32, y: f32| {
            app.slint_pointer_wide(x, y, 0.0);
            app.tick(&Input::default());
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
            app.tick(&Input::default());
        };
        let r = preset_rect(3);
        tap(&mut app, r.x as f32 + 20.0, r.y as f32 + 10.0);
        assert_eq!(app.patch, 4, "SUB BASS is patch 5");
        let before = app.val(C_CUTOFF);
        let (x, y) = (macro_x(1) as f32 + 60.0, MACRO_Y as f32 + 30.0);
        tap(&mut app, x, y);
        assert_eq!(app.val(C_CUTOFF), before, "a tap only selects");
        std::thread::sleep(std::time::Duration::from_millis(450));
        app.slint_pointer_wide(x, y, 0.0);
        for k in 1..=8 {
            app.slint_pointer_wide(x + k as f32 * 8.0, y, 0.0);
        }
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_ne!(app.val(C_CUTOFF), before);
        std::thread::sleep(std::time::Duration::from_millis(450));
        tap(&mut app, x, y);
        tap(&mut app, x, y);
        assert_eq!(app.val(C_CUTOFF), CTLS[C_CUTOFF].default, "a double tap is the control's default");
    }
}
