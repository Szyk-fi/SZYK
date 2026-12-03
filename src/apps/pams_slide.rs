//! Pam's Workout's slide, the "Fluchtpunkt" look (after a 1960 cover of boxes running to one vanishing point): HOME is
//! the ten channels as beams from one point, each beam as long as that channel's output now, the chosen channel white,
//! with its card (shape, clock, width, target) on the left and its scope on the right. Then SHAPE, EUCLID, QUANT,
//! TIMING, ROUTE and GLOBAL. The controls are `pams`' own play-kit controls (the channel picker, the clock, every
//! per-channel setting, the target and the quantizer's scale and root); nothing here changes the modulation.

use super::pams::*;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};

const N_: Bl = Bl::Normal;

pub const DARK: Pal = Pal { dark: true, bg: 0x0b0b0d, fg: 0xf3f1f7, dim: 0xb9aed0, hair: 0x35323f, acc: 0xf5ee2c, acc2: 0xb9aed0, card: 0x17171b, card2: 0x26242d, chip: 0x17171b, chip_t: 0xf3f1f7, on: 0xf5ee2c, on_t: 0x0b0b0d, mid: 0x6d6880, core: 0xf3f1f7 };
pub const LIGHT: Pal = Pal { dark: false, bg: 0xf3f1f7, fg: 0x17171b, dim: 0x5c5670, hair: 0xd5d0e0, acc: 0xd9cf00, acc2: 0x8a7cb0, card: 0xe4e0ee, card2: 0xd5d0e0, chip: 0xe4e0ee, chip_t: 0x17171b, on: 0xd9cf00, on_t: 0x0b0b0d, mid: 0x8d869f, core: 0x17171b };

static PANELS: [Panel; 7] = [
    Panel { name: "HOME", width: W },
    Panel { name: "SHAPE", width: W },
    Panel { name: "EUCLID", width: W },
    Panel { name: "QUANT", width: W },
    Panel { name: "TIMING", width: W },
    Panel { name: "ROUTE", width: W },
    Panel { name: "GLOBAL", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 6] = [
    Page { name: "SHAPE", note: "What the chosen channel draws: Ramp, Hump or Square (Width and Phase shape it), Euclidean or Sample & Hold; Slew smooths it, Invert flips it.", ctrls: &[C_SHAPE, C_WIDTH, C_PHASE, C_SLEW, C_INVERT], graph: g_shape },
    Page { name: "EUCLID", note: "Steps, pulses and rotation of the Euclidean shape: the pulses are spread as evenly as they go round the ring.", ctrls: &[C_EUCLID_STEPS, C_EUCLID_PULSES, C_EUCLID_ROTATION], graph: g_euclid },
    Page { name: "QUANT", note: "The quantizer turns the smooth output into steps of a scale; Level and Offset set where the modulation sits.", ctrls: &[C_QUANTIZER, C_Q_SCALE, C_Q_ROOT, C_LEVEL, C_OFFSET], graph: g_quant },
    Page { name: "TIMING", note: "Each channel's clock is the master BPM times its mod; Swing pushes the off-beats late, Human loosens every one.", ctrls: &[C_CLOCK_MOD, C_SWING, C_HUMAN, C_BPM], graph: g_timing },
    Page { name: "ROUTE", note: "Where the chosen channel goes: an app and one of its inputs. It adds to the dial and never overwrites it.", ctrls: &[C_LEVEL, C_OFFSET, C_INVERT, C_TARGET, C_TARGET_INPUT], graph: g_route },
    Page { name: "GLOBAL", note: "The master clock for all ten channels, and the channel the sliders are on.", ctrls: &[C_BPM, C_CHANNEL], graph: g_global },
];

static PRESETS: [Preset; 5] = [
    Preset { name: "SLOW 60", vals: &[(C_BPM, 20.0 / 260.0)] },
    Preset { name: "120", vals: &[(C_BPM, 80.0 / 260.0)] },
    Preset { name: "FAST 160", vals: &[(C_BPM, 120.0 / 260.0)] },
    Preset { name: "STEADY", vals: &[(C_SWING, 0.0), (C_HUMAN, 0.0)] },
    Preset { name: "LOOSE", vals: &[(C_SWING, 0.5), (C_HUMAN, 0.4)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "pams",
    title: "PAM'S WORKOUT",
    sub: "FLUCHTPUNKT",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [C_CHANNEL, C_BPM, C_SHAPE, C_CLOCK_MOD, C_LEVEL],
    presets: &PRESETS,
    pages: &PAGES,
};

fn sel(ctx: &Ctx) -> usize {
    (ctx.meter("SEL").round() as usize).min(NUM_CHANNELS - 1)
}

fn last(ctx: &Ctx, i: usize) -> f32 {
    ctx.lanes.get(i).and_then(|l| l.last()).copied().unwrap_or(0.0).clamp(-1.0, 1.0)
}

fn int(ctx: &Ctx, i: usize, or: usize) -> usize {
    ctx.t(i).trim().parse().unwrap_or(or)
}

fn on(ctx: &Ctx, i: usize) -> bool {
    ctx.t(i) == "on"
}

fn shape_ix(ctx: &Ctx) -> usize {
    SHAPE_NAMES.iter().position(|n| *n == ctx.t(C_SHAPE)).unwrap_or(0)
}

/// A box running to the vanishing point `vp`: its front face `(x, y, w, h)`, its back face `k` of the way there.
fn prism(c: &mut Canvas, f: (f32, f32, f32, f32), vp: (f32, f32), k: f32, front: u32, top: u32, side: u32) {
    let (x, y, w, h) = f;
    let back = |px: f32, py: f32| (vp.0 + (px - vp.0) * k, vp.1 + (py - vp.1) * k);
    let fc = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    let bc: Vec<(f32, f32)> = fc.iter().map(|(a, b)| back(*a, *b)).collect();
    let mut pen = Pen::new(c);
    if vp.0 > x + w {
        pen.poly(&[fc[1], bc[1], bc[2], fc[2]], side, 1.0);
    }
    if vp.0 < x {
        pen.poly(&[fc[0], bc[0], bc[3], fc[3]], side, 1.0);
    }
    if vp.1 > y + h {
        pen.poly(&[fc[3], bc[3], bc[2], fc[2]], top, 1.0);
    }
    if vp.1 < y {
        pen.poly(&[fc[0], bc[0], bc[1], fc[1]], top, 1.0);
    }
    pen.poly(&fc, front, 1.0);
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let s = sel(ctx);
    // the card: the chosen channel
    Pen::new(c).rect(24.0, 98.0, 214.0, 162.0, p.card, 1.0, N_);
    txt(c, &format!("CHANNEL {}", s + 1), 38, 120, Face::M14, p.dim, -1, 1.0);
    txt(c, &ui_kit::elide(ctx.t(C_SHAPE), Face::C46, 0.0, 190), 38, 164, Face::C46, p.fg, -1, 0.0);
    txt(c, &format!("Clock {}  \u{b7}  {} BPM", ctx.t(C_CLOCK_MOD), ctx.t(C_BPM)), 38, 190, Face::M14, p.acc, -1, 0.0);
    txt(c, &format!("Width {}  Phase {}", ctx.t(C_WIDTH), ctx.t(C_PHASE)), 38, 212, Face::M14, p.dim, -1, 0.0);
    txt(c, &format!("Slew {}  Level {}", ctx.t(C_SLEW), ctx.t(C_LEVEL)), 38, 232, Face::M14, p.dim, -1, 0.0);
    txt(c, &ui_kit::elide(&format!("To {}", ctx.t(C_TARGET)), Face::M14, 0.0, 190), 38, 252, Face::M14, p.fg, -1, 0.0);
    // the ten beams
    let vp = (456.0f32, 179.0f32);
    for i in 0..NUM_CHANNELS {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / NUM_CHANNELS as f32;
        let v = (last(ctx, i) + 1.0) / 2.0;
        let len = 34.0 + v * 36.0;
        let size = if i == s { 26.0 } else { 18.0 };
        let (cx, cy) = (vp.0 + a.cos() * len, vp.1 + a.sin() * len);
        let front = if i == s { p.fg } else if last(ctx, i) >= 0.0 { p.acc } else { p.acc2 };
        let side = if i == s { p.acc } else if last(ctx, i) >= 0.0 { p.acc2 } else { p.acc };
        prism(c, (cx - size / 2.0, cy - size / 2.0, size, size), vp, 0.35, front, p.fg, side);
        txt(c, &(i + 1).to_string(), (vp.0 + a.cos() * (len + 26.0)) as i32, (vp.1 + a.sin() * (len + 26.0)) as i32 + 5, Face::C14, if i == s { p.acc } else { p.fg }, 0, 0.0);
    }
    // the chosen channel's scope
    let r = Rect::new(588, 112, 188, 136);
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, p.card, 1.0, N_);
    Pen::new(c).rect(r.x as f32, (r.y + r.h / 2) as f32, r.w as f32, 1.0, p.hair, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, (r.y + r.h / 2) as f32 - v.clamp(-1.0, 1.0) * r.h as f32 * 0.42)).collect();
        Pen::new(c).polyline(&pts, 2.5, p.acc, 1.0);
    }
    txt(c, &format!("{:+.2}", last(ctx, s)), 770, 242, Face::M14, p.fg, 1, 0.0);
    if ctx.running == Some(false) {
        txt(c, "STOPPED", 776, 130, Face::M14, p.dim, 1, 1.0);
    }
}

/// The value of shape `k` at cycle position `t` (0..1), width `w`: the same shapes as the module's.
fn shape_at(k: usize, t: f32, w: f32, euclid: &[bool], hold: &[f32]) -> f32 {
    let t = t.rem_euclid(1.0);
    match k {
        0 => t * 2.0 - 1.0,
        1 => 1.0 - t * 2.0,
        2 => {
            let w = w.clamp(0.05, 0.95);
            (if t < w { t / w } else { 1.0 - (t - w) / (1.0 - w) }) * 2.0 - 1.0
        }
        3 => {
            if t < w.clamp(0.01, 0.99) {
                1.0
            } else {
                -1.0
            }
        }
        4 => {
            if euclid.is_empty() {
                -1.0
            } else if euclid[((t * euclid.len() as f32) as usize).min(euclid.len() - 1)] {
                1.0
            } else {
                -1.0
            }
        }
        _ => hold[((t * hold.len() as f32) as usize).min(hold.len() - 1)],
    }
}

fn euclid(steps: usize, pulses: usize, rot: usize) -> Vec<bool> {
    let steps = steps.clamp(1, MAX_EUCLID_STEPS);
    let pulses = pulses.min(steps);
    let mut pat = vec![false; steps];
    if pulses > 0 {
        let mut bucket = 0.0f32;
        for slot in pat.iter_mut() {
            bucket += pulses as f32 / steps as f32;
            if bucket >= 1.0 {
                bucket -= 1.0;
                *slot = true;
            }
        }
    }
    (0..steps).map(|i| pat[(i + rot) % steps]).collect()
}

fn pattern(ctx: &Ctx) -> Vec<bool> {
    euclid(int(ctx, C_EUCLID_STEPS, 16), int(ctx, C_EUCLID_PULSES, 4), int(ctx, C_EUCLID_ROTATION, 0))
}

fn g_shape(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 6, r.w, r.h - 36);
    let k = shape_ix(ctx);
    let w: f32 = ctx.t(C_WIDTH).parse().unwrap_or(0.5);
    let ph: f32 = ctx.t(C_PHASE).parse().unwrap_or(0.0);
    let slew: f32 = ctx.t(C_SLEW).parse().unwrap_or(0.0);
    let inv = on(ctx, C_INVERT);
    let pat = pattern(ctx);
    let hold: Vec<f32> = (0..6).map(|i| ((i * 7 + 3) % 11) as f32 / 5.5 - 1.0).collect();
    let n = 160;
    let mut state = 0.0f32;
    let a = 1.0 - slew * 0.9;
    let mut pts = Vec::new();
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let v = shape_at(k, u * 2.0 + ph, w, &pat, &hold) * if inv { -1.0 } else { 1.0 };
        state += (v - state) * a;
        pts.push((area.x as f32 + u * area.w as f32, area.y as f32 + area.h as f32 / 2.0 - state * area.h as f32 * 0.42));
    }
    Pen::new(c).rect(area.x as f32, area.y as f32 + area.h as f32 / 2.0, area.w as f32, 1.0, p.hair, 1.0, N_);
    Pen::new(c).polyline(&pts, 3.0, p.acc, 1.0);
    cap(c, ctx, &format!("{} \u{b7} CHANNEL {}", ctx.t(C_SHAPE), sel(ctx) + 1).to_uppercase(), r.x, r.y + r.h - 2);
}

fn g_euclid(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let pat = pattern(ctx);
    let n = pat.len();
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + (r.h as f32 - 20.0) / 2.0 + 4.0);
    let rad = ((r.h as f32 - 60.0) / 2.0).min(70.0);
    let vp = (cx, cy);
    for (i, on) in pat.iter().enumerate() {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / n as f32;
        let size = if *on { 18.0 } else { 11.0 };
        let (x, y) = (cx + a.cos() * rad, cy + a.sin() * rad);
        prism(c, (x - size / 2.0, y - size / 2.0, size, size), vp, 0.45, if *on { p.acc } else { p.acc2 }, p.fg, if *on { p.acc2 } else { p.acc });
    }
    txt(c, &format!("{}/{}", int(ctx, C_EUCLID_PULSES, 4), n), cx as i32, cy as i32 + 8, Face::C24, p.fg, 0, 0.0);
    cap(c, ctx, &format!("ROTATE {} \u{b7} CHANNEL {}", int(ctx, C_EUCLID_ROTATION, 0), sel(ctx) + 1), r.x, r.y + r.h - 2);
}

fn g_quant(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let scale = ctx.step(C_Q_SCALE);
    let root = ctx.step(C_Q_ROOT);
    let intervals: Vec<i32> = crate::apps::plaits::SCALE_TYPES[scale % crate::apps::plaits::SCALE_TYPES.len()].1.to_vec();
    let q = on(ctx, C_QUANTIZER);
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 30);
    let rows = 12;
    for k in 0..rows {
        let y = area.y as f32 + (rows - 1 - k) as f32 * area.h as f32 / rows as f32;
        let inscale = intervals.iter().any(|i| (i + root as i32).rem_euclid(12) == k);
        Pen::new(c).rect(area.x as f32, y, area.w as f32, area.h as f32 / rows as f32 - 1.5, if inscale { p.card2 } else { p.card }, 1.0, N_);
        if k == root as i32 {
            Pen::new(c).rect(area.x as f32, y, 6.0, area.h as f32 / rows as f32 - 1.5, p.acc, 1.0, N_);
        }
    }
    // the chosen channel's last seconds, smooth or stepped to the scale
    let lane = ctx.lanes.get(sel(ctx)).cloned().unwrap_or_default();
    if lane.len() > 1 {
        let total = (intervals.len() * 3) as f32;
        let pts: Vec<(f32, f32)> = lane.iter().enumerate().map(|(i, v)| {
            let mut v = *v;
            if q {
                let idx = (((v * 0.5 + 0.5) * total).round() as i32).clamp(0, total as i32 - 1) as usize;
                let semi = intervals[idx % intervals.len()] + root as i32 + (idx / intervals.len()) as i32 * 12;
                v = (semi as f32 / 36.0).clamp(-1.0, 1.0);
            }
            (area.x as f32 + i as f32 / (lane.len() - 1) as f32 * area.w as f32, area.y as f32 + area.h as f32 / 2.0 - v * area.h as f32 * 0.45)
        }).collect();
        Pen::new(c).polyline(&pts, 2.5, p.acc, 1.0);
    }
    cap(c, ctx, &format!("{} {} \u{b7} {}", ctx.t(C_Q_ROOT), ctx.t(C_Q_SCALE), if q { "QUANTIZING" } else { "OFF" }).to_uppercase(), r.x, r.y + r.h - 2);
}

fn g_timing(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sw = ctx.n(C_SWING);
    let hu = ctx.n(C_HUMAN);
    let rows = 4;
    for row in 0..rows {
        let y = r.y as f32 + 14.0 + row as f32 * ((r.h as f32 - 54.0) / rows as f32);
        Pen::new(c).rect(r.x as f32, y + 16.0, r.w as f32, 1.0, p.hair, 1.0, N_);
        for k in 0..16 {
            let off = if k % 2 == 1 { sw * 0.6 * r.w as f32 / 16.0 } else { 0.0 };
            let jit = (((k * 37 + row * 91) % 13) as f32 / 6.5 - 1.0) * hu * 9.0;
            let x = r.x as f32 + k as f32 * r.w as f32 / 16.0 + off + jit + 6.0;
            Pen::new(c).rect(x, y, 10.0, 16.0, if k % 4 == 0 { p.acc } else { p.acc2 }, 1.0, N_);
        }
    }
    cap(c, ctx, &format!("CLOCK {} \u{b7} {} BPM", ctx.t(C_CLOCK_MOD), ctx.t(C_BPM)), r.x, r.y + r.h - 2);
}

fn g_route(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let s = sel(ctx);
    for i in 0..NUM_CHANNELS {
        let y = r.y as f32 + 2.0 + i as f32 * ((r.h as f32 - 34.0) / NUM_CHANNELS as f32);
        let v = (last(ctx, i) + 1.0) / 2.0;
        txt(c, &(i + 1).to_string(), r.x + 12, y as i32 + 11, Face::C14, if i == s { p.acc } else { p.fg }, 0, 0.0);
        Pen::new(c).rect(r.x as f32 + 28.0, y + 2.0, r.w as f32 - 28.0, 8.0, p.card, 1.0, N_);
        Pen::new(c).rect(r.x as f32 + 28.0, y + 2.0, (r.w as f32 - 28.0) * v, 8.0, if i == s { p.acc } else { p.mid }, 1.0, N_);
    }
    cap(c, ctx, &ui_kit::elide(&format!("CH {} TO {} \u{b7} {}", s + 1, ctx.t(C_TARGET), ctx.t(C_TARGET_INPUT)).to_uppercase(), Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}

fn g_global(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let s = sel(ctx);
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 34);
    Pen::new(c).rect(area.x as f32, area.y as f32 + area.h as f32 / 2.0, area.w as f32, 1.0, p.hair, 1.0, N_);
    for pass in 0..2 {
        for i in 0..NUM_CHANNELS {
            if (i == s) != (pass == 1) {
                continue;
            }
            let lane = match ctx.lanes.get(i) {
                Some(l) if l.len() > 1 => l,
                _ => continue,
            };
            let pts: Vec<(f32, f32)> = lane.iter().enumerate().map(|(k, v)| (area.x as f32 + k as f32 / (lane.len() - 1) as f32 * area.w as f32, area.y as f32 + area.h as f32 / 2.0 - v * area.h as f32 * 0.45)).collect();
            Pen::new(c).polyline(&pts, if i == s { 3.0 } else { 1.2 }, if i == s { p.acc } else { p.acc2 }, 1.0);
        }
    }
    cap(c, ctx, &format!("{} BPM \u{b7} ALL TEN CHANNELS", ctx.t(C_BPM)), r.x, r.y + r.h - 2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_pams_own_controls() {
        use crate::app::play_kit::PlayHost;
        let app = super::super::pams::slide_test_app();
        for (i, n) in [(C_CHANNEL, "Channel"), (C_BPM, "Clock"), (C_SHAPE, "Shape"), (C_CLOCK_MOD, "Clock Mod"), (C_LEVEL, "Level"), (C_TARGET, "Target App"), (C_TARGET_INPUT, "Target Input"), (C_Q_SCALE, "Main scale"), (C_Q_ROOT, "Root note")] {
            assert_eq!(app.kit_label(i), n);
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::pams::slide_test_app();
        let dir = std::env::temp_dir().join(format!("pams-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_tap_selects_and_a_double_tap_puts_back() {
        use crate::app::play_kit::PlayHost;
        use crate::app::App;
        let mut app = super::super::pams::slide_test_app();
        let before = app.instrument_settings()[C_LEVEL].value.clone();
        let x = crate::ui_kit::slide_kit::macro_x(4) as f32 + 40.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 40.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.instrument_settings()[C_LEVEL].value, before, "a tap only selects");
        app.kit_set_norm(C_LEVEL, 0.2);
        assert_ne!(app.instrument_settings()[C_LEVEL].value, before);
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(app.instrument_settings()[C_LEVEL].value, before, "a double tap is the default");
    }

    #[test]
    fn the_channel_slider_picks_the_channel_the_others_edit() {
        use crate::app::play_kit::PlayHost;
        let mut app = super::super::pams::slide_test_app();
        app.kit_set_norm(C_CHANNEL, 3.0 / 9.0);
        app.kit_set_norm(C_LEVEL, 0.25);
        assert_eq!(app.kit_value(C_LEVEL), "0.25");
        app.kit_set_norm(C_CHANNEL, 0.0);
        assert_eq!(app.kit_value(C_LEVEL), "1.00", "channel 1 is untouched");
        app.kit_set_norm(C_CHANNEL, 3.0 / 9.0);
        assert_eq!(app.kit_value(C_LEVEL), "0.25");
    }
}
