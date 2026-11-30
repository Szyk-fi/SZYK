//! Turing Machine's slide, the "Gates" look: HOME is the shift register itself, its sixteen bits in a row (only the
//! loop's own length lit), the two bits that make the gate marked A and B, and the pulse, the CV and the keep
//! probability that come out of it. LOCK, WEIGHTS, GATES and OUTPUT hold the sixteen controls of `turing_machine.rs`.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The control indices of `turing_machine.rs` (a test checks their names).
pub const LOCKS: usize = 0;
pub const RATE: usize = 1;
pub const LENGTH: usize = 2;
pub const SCALE: usize = 3;
pub const WEIGHT_1: usize = 4;
pub const PULSE_LEVEL: usize = 9;
pub const GATE_LEVEL: usize = 10;
pub const VOLTS_LEVEL: usize = 11;
pub const GATE_BIT_A: usize = 12;
pub const GATE_BIT_B: usize = 13;
pub const GATE_MODE: usize = 14;
pub const WRITE: usize = 15;
pub const NAMES: [&str; 16] = [
    "Locks", "Rate", "Length", "Scale", "CV Weight 1", "CV Weight 2", "CV Weight 3", "CV Weight 4", "CV Weight 5", "Pulse Lvl", "Gate Lvl", "ExpCV Lvl", "Gate Bit A", "Gate Bit B", "Gate Mode", "Write",
];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf4efe9, fg: 0x2a160a, dim: 0x7d6a5c, hair: 0xe3d9ce, acc: 0xb4470f, acc2: 0x0f766e, card: 0xeae1d6, card2: 0xdccfc0, chip: 0xe4d9cc, chip_t: 0x2a160a, on: 0xb4470f, on_t: 0xf4efe9, mid: 0xa08b78, core: 0x2a160a };
pub const DARK: Pal = Pal { dark: true, bg: 0x130a05, fg: 0xf7ece2, dim: 0xae9b8b, hair: 0x2e1d12, acc: 0xff8a4c, acc2: 0x4fd1c5, card: 0x1d120a, card2: 0x2e1d12, chip: 0x25170d, chip_t: 0xecdccd, on: 0xff8a4c, on_t: 0x130a05, mid: 0x907c6a, core: 0xf7ece2 };

static PANELS: [Panel; 5] = [Panel { name: "HOME", width: W }, Panel { name: "LOCK", width: W }, Panel { name: "WEIGHTS", width: W }, Panel { name: "GATES", width: W }, Panel { name: "OUTPUT", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 4] = [
    Page { name: "LOCK", note: "Locks decides whether the loop repeats or changes. Noon always flips a coin, either side keeps the bit more often, fully locked it repeats forever.", ctrls: &[LOCKS, LENGTH, RATE], graph: g_lock },
    Page { name: "WEIGHTS", note: "Five weights set how much each of the register's bits counts towards the CV, so they shape the melody the loop makes.", ctrls: &[WEIGHT_1, WEIGHT_1 + 1, WEIGHT_1 + 2, WEIGHT_1 + 3, WEIGHT_1 + 4], graph: g_weights },
    Page { name: "GATES", note: "The gate is made from one bit or two of the register. Single follows A; OR fires when either is set; AND only when both are.", ctrls: &[GATE_BIT_A, GATE_BIT_B, GATE_MODE, WRITE], graph: g_gates },
    Page { name: "OUTPUT", note: "How loud each output is: the melody CV, the pulse, and the expander's gate and CV.", ctrls: &[SCALE, PULSE_LEVEL, GATE_LEVEL, VOLTS_LEVEL], graph: g_out },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Length steps 2 3 4 5 6 8 12 16: 16 is 1.0, 12 is .857, 8 is .714, 4 is .286.
static PRESETS: [Preset; 6] = [
    pre!("LOCKED LOOP", [(LOCKS, 1.0), (LENGTH, 0.714), (RATE, 0.3)]),
    pre!("WANDER", [(LOCKS, 0.78), (LENGTH, 1.0), (RATE, 0.3)]),
    pre!("DRIFT", [(LOCKS, 0.9), (LENGTH, 0.857), (RATE, 0.25)]),
    pre!("CHAOS", [(LOCKS, 0.55), (LENGTH, 1.0), (RATE, 0.45)]),
    pre!("SHORT FOUR", [(LOCKS, 0.97), (LENGTH, 0.286), (RATE, 0.35)]),
    pre!("MIRROR", [(LOCKS, 0.05), (LENGTH, 0.714), (RATE, 0.3)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "turing_machine",
    title: "TURING MACHINE",
    sub: "GATES",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: Some((LOCKS, RATE)),
    pad_box: HERO,
    macros: [LOCKS, RATE, LENGTH, SCALE, GATE_MODE],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The register as the app reports it: bit 0..16, then `[length, write, keep, pulse, cv, exp gate, volts cv]`.
fn bits(ctx: &Ctx) -> Vec<bool> {
    (0..16).map(|i| ctx.lanes.first().and_then(|l| l.get(i)).copied().unwrap_or(0.0) > 0.5).collect()
}

fn info(ctx: &Ctx, i: usize) -> f32 {
    ctx.lanes.get(1).and_then(|l| l.get(i)).copied().unwrap_or(0.0)
}

fn length(ctx: &Ctx) -> usize {
    (info(ctx, 0) as usize).clamp(1, 16)
}

/// The two gate bits, A and B (B is `None` when off).
fn gate_bits(ctx: &Ctx) -> (usize, Option<usize>) {
    let a = (ctx.n(GATE_BIT_A) * 15.0).round() as usize;
    let b = (ctx.n(GATE_BIT_B) * 16.0).round() as usize;
    (a, if b >= 16 { None } else { Some(b) })
}

fn register(c: &mut Canvas, ctx: &Ctx, x0: i32, y: i32, cw: i32, ch: i32) {
    let p = &ctx.pal;
    let b = bits(ctx);
    let len = length(ctx);
    let (ga, gb) = gate_bits(ctx);
    for i in 0..16usize {
        let x = (x0 + i as i32 * cw) as f32;
        let live = i < len;
        let (fill, a) = if !live { (p.hair, 0.6) } else if b[i] { (p.acc, 1.0) } else { (p.card2, 1.0) };
        Pen::new(c).rect(x + 2.0, y as f32, (cw - 4) as f32, ch as f32, fill, a, N_);
        if live {
            txt(c, if b[i] { "1" } else { "0" }, x as i32 + cw / 2, y + ch / 2 + 6, Face::M14, if b[i] { p.on_t } else { p.dim }, 0, 0.0);
        }
        if i == len.saturating_sub(1) {
            Pen::new(c).rect(x + 2.0, (y + ch + 3) as f32, (cw - 4) as f32, 3.0, p.acc2, 1.0, N_);
        }
        for (mark, lab) in [(Some(ga), "A"), (gb, "B")] {
            if mark == Some(i) {
                Pen::new(c).rect(x + 1.0, y as f32 - 2.0, (cw - 2) as f32, ch as f32 + 4.0, p.acc2, 0.0, N_);
                Pen::new(c).ring(x + cw as f32 / 2.0, y as f32 - 11.0, 8.0, 1.8, p.acc2, 1.0, N_);
                txt(c, lab, x as i32 + cw / 2, y - 6, Face::M14, p.acc2, 0, 0.0);
            }
        }
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    register(c, ctx, r.x, r.y + 34, 47, 48);
    let pulse = info(ctx, 3) > 0.5;
    let cv = info(ctx, 4).clamp(0.0, 1.0);
    // the gate lamp, the CV and the odds
    let y = r.y + 112;
    Pen::new(c).disc((r.x + 22) as f32, (y + 14) as f32, 13.0, if pulse { p.acc2 } else { p.card2 }, 1.0, N_);
    txt(c, "GATE", r.x + 44, y + 20, Face::S14, p.fg, -1, 1.0);
    txt(c, &format!("CV {:.2}", cv), r.x + 150, y + 20, Face::S14, p.fg, -1, 1.0);
    Pen::new(c).rect((r.x + 240) as f32, (y + 8) as f32, 200.0, 10.0, p.hair, 1.0, N_);
    Pen::new(c).rect((r.x + 240) as f32, (y + 8) as f32, 200.0 * cv, 10.0, p.acc, 1.0, N_);
    txt(c, &format!("KEEP {:.0}%", info(ctx, 2) * 100.0), r.x + 470, y + 20, Face::S14, p.fg, -1, 1.0);
    txt(c, &format!("{} \u{b7} {} \u{b7} {}", ctx.t(GATE_MODE).to_uppercase(), ctx.t(WRITE).to_uppercase(), ctx.t(LOCKS).to_uppercase()), r.x + r.w - 4, y + 20, Face::M14, p.dim, 1, 0.0);
    cap(c, ctx, &format!("{} BITS IN THE LOOP", length(ctx)), r.x + 4, r.y + 12);
}

fn g_lock(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 36);
    // the keep probability across the knob: 100% at both ends, a coin toss at noon
    let pts: Vec<(f32, f32)> = (0..=40)
        .map(|i| {
            let t = i as f32 / 40.0;
            let keep = ((t - 0.5).abs() * 2.0).clamp(0.0, 1.0);
            (area.x as f32 + t * area.w as f32, (area.y + area.h) as f32 - keep * area.h as f32)
        })
        .collect();
    Pen::new(c).polyline(&pts, 2.5, p.mid, 1.0);
    let t = ctx.n(LOCKS);
    let keep = ((t - 0.5).abs() * 2.0).clamp(0.0, 1.0);
    Pen::new(c).disc(area.x as f32 + t * area.w as f32, (area.y + area.h) as f32 - keep * area.h as f32, 7.0, p.acc, 1.0, N_);
    cap(c, ctx, "CHANCE THE BIT IS KEPT", r.x, r.y + r.h - 4);
}

fn g_weights(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let bw = r.w / 5;
    for i in 0..5 {
        let v = ctx.n(WEIGHT_1 + i);
        let h = 10.0 + v * (r.h - 56) as f32;
        Pen::new(c).rect((r.x + i as i32 * bw + 8) as f32, (r.y + r.h - 28) as f32 - h, (bw - 16) as f32, h, p.acc, 0.35 + 0.65 * v, N_);
    }
    cap(c, ctx, "WEIGHT OF EACH CV BIT", r.x, r.y + r.h - 4);
}

fn g_gates(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    register(c, ctx, r.x, r.y + 34, 13, 40);
    let (a, b) = gate_bits(ctx);
    cap(c, ctx, &format!("A = BIT {}   B = {}", a + 1, b.map(|b| format!("BIT {}", b + 1)).unwrap_or_else(|| "OFF".into())), r.x, r.y + r.h - 40);
    txt(c, &ctx.t(GATE_MODE).to_uppercase(), r.x, r.y + r.h - 8, Face::C24, p.fg, -1, 0.0);
}

fn g_out(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for (i, (name, ctl)) in [("CV", SCALE), ("PULSE", PULSE_LEVEL), ("GATE", GATE_LEVEL), ("EXP CV", VOLTS_LEVEL)].iter().enumerate() {
        let y = r.y + 10 + i as i32 * 36;
        txt(c, name, r.x, y + 18, Face::M14, p.dim, -1, 0.0);
        Pen::new(c).rect((r.x + 70) as f32, (y + 6) as f32, (r.w - 80) as f32, 12.0, p.hair, 1.0, N_);
        Pen::new(c).rect((r.x + 70) as f32, (y + 6) as f32, (r.w - 80) as f32 * ctx.n(*ctl), 12.0, p.acc, 1.0, N_);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_the_machines_own_controls() {
        let app = super::super::turing_machine::slide_test_app();
        use crate::app::play_kit::PlayHost;
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(app.kit_label(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::turing_machine::slide_test_app();
        let dir = std::env::temp_dir().join(format!("tm-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
