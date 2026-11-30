//! Peaks' slide, the "Shape" look: HOME shows what the two processors are putting out, the last two seconds of A and
//! B (their lanes, from `Peaks::model`), with A's first two pots on the picture as a pad. CHANNEL A and CHANNEL B hold
//! a processor's function and four pots each; FIRMWARE holds the firmware and Dead Man's Catch's function lists.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The control indices of `peaks.rs` (a test checks their names).
pub const A_FUNC: usize = 0;
pub const A_POT: [usize; 4] = [1, 2, 3, 4];
pub const B_FUNC: usize = 5;
pub const B_POT: [usize; 4] = [6, 7, 8, 9];
pub const FIRMWARE: usize = 10;
pub const A_DMC: usize = 11;
pub const B_DMC: usize = 12;
pub const NAMES: [&str; 13] = ["A Function", "A Pot 1", "A Pot 2", "A Pot 3", "A Pot 4", "B Function", "B Pot 1", "B Pot 2", "B Pot 3", "B Pot 4", "Firmware", "A DMC Function", "B DMC Function"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf2f2ee, fg: 0x121512, dim: 0x666b66, hair: 0xdadad2, acc: 0x1c8a3c, acc2: 0xd98a12, card: 0xe8e8e1, card2: 0xdcdcd3, chip: 0xe2e2da, chip_t: 0x121512, on: 0x1c8a3c, on_t: 0xf2f2ee, mid: 0x7d837d, core: 0x121512 };
pub const DARK: Pal = Pal { dark: true, bg: 0x000000, fg: 0xe9eee9, dim: 0x8a918a, hair: 0x1a1d1a, acc: 0x36d65a, acc2: 0xffa21f, card: 0x0b0d0b, card2: 0x151815, chip: 0x111411, chip_t: 0xcfd5cf, on: 0x36d65a, on_t: 0x000000, mid: 0x6a726a, core: 0xe9eee9 };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "CHANNEL A", width: W }, Panel { name: "CHANNEL B", width: W }, Panel { name: "FIRMWARE", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "CHANNEL A", note: "The first processor: its function, then the four pots that function gives it. Pads in the lower half gate it.", ctrls: &[A_FUNC, 1, 2, 3, 4], graph: g_a },
    Page { name: "CHANNEL B", note: "The second processor, the same: a function and its four pots. Pads in the upper half gate it.", ctrls: &[B_FUNC, 6, 7, 8, 9], graph: g_b },
    Page { name: "FIRMWARE", note: "Stock Peaks, or Dead Man's Catch with twenty-six functions. The two lists only count on Dead Man's Catch.", ctrls: &[FIRMWARE, A_DMC, B_DMC], graph: g_fw },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Functions are positions of twelve: Envelope 0, LFO 1/11, Tap LFO 2/11, Bass drum 3/11, Snare 4/11, Hi-hat 5/11.
static PRESETS: [Preset; 6] = [
    pre!("ENVELOPES", [(A_FUNC, 0.0), (B_FUNC, 0.0), (1, 0.12), (2, 0.4), (3, 0.55), (4, 0.5), (6, 0.3), (7, 0.4), (8, 0.5), (9, 0.5)]),
    pre!("LFO PAIR", [(A_FUNC, 0.0909), (B_FUNC, 0.0909), (1, 0.45), (2, 0.0), (3, 0.5), (4, 0.0), (6, 0.6), (7, 0.0), (8, 0.5), (9, 0.25)]),
    pre!("TAP LFOS", [(A_FUNC, 0.1818), (B_FUNC, 0.1818), (1, 1.0), (2, 0.0), (3, 0.5), (4, 0.0), (6, 1.0), (7, 0.25), (8, 0.5), (9, 0.0)]),
    pre!("808 PAIR", [(A_FUNC, 0.2727), (B_FUNC, 0.3636), (1, 0.4), (2, 0.5), (3, 0.5), (4, 0.4), (6, 0.4), (7, 0.5), (8, 0.5), (9, 0.5)]),
    pre!("HATS + FM", [(A_FUNC, 0.4545), (B_FUNC, 0.5454), (1, 0.4), (2, 0.5), (3, 0.5), (4, 0.5), (6, 0.4), (7, 0.5), (8, 0.5), (9, 0.5)]),
    pre!("SHAPER + RANDOM", [(A_FUNC, 0.6363), (B_FUNC, 0.7272), (1, 0.4), (2, 0.5), (3, 0.5), (4, 0.5), (6, 0.4), (7, 0.5), (8, 0.5), (9, 0.5)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "peaks",
    title: "PEAKS",
    sub: "SHAPE",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: Some((1, 2)),
    pad_box: crate::ui_kit::slide_kit::HERO,
    macros: [1, 2, 6, 7, A_FUNC],
    presets: &PRESETS,
    pages: &PAGES,
};

fn trace(c: &mut Canvas, l: &[f32], r: Rect, t: f32, col: u32) {
    if l.len() < 2 {
        return;
    }
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for v in l {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    // outputs run 0..1 for a CV and -1..1 for a bipolar one; keep the lane's own scale when it is the wider
    let (lo, hi) = (lo.min(0.0), hi.max(1.0));
    let n = l.len();
    let pts: Vec<(f32, f32)> = l.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, r.y as f32 + r.h as f32 - (v - lo) / (hi - lo) * r.h as f32)).collect();
    Pen::new(c).polyline(&pts, t, col, 1.0);
}

fn live(ctx: &Ctx, k: usize) -> bool {
    ctx.lanes.get(k).is_some_and(|l| l.iter().any(|v| v.abs() > 1e-4))
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let half = (r.h - 44) / 2;
    for k in 0..2 {
        let row = Rect::new(r.x + 8, r.y + 8 + k as i32 * (half + 6), r.w - 16, half - 6);
        Pen::new(c).rect(row.x as f32, (row.y + row.h) as f32, row.w as f32, 1.0, p.hair, 1.0, N_);
        if live(ctx, k) {
            trace(c, &ctx.lanes[k], row, 2.5, if k == 0 { p.acc } else { p.acc2 });
        }
        let f = ctx.t(if k == 0 { A_FUNC } else { B_FUNC }).to_uppercase();
        txt(c, &format!("{} · {}", if k == 0 { "A" } else { "B" }, f), row.x + 4, row.y + 16, Face::S14, p.fg, -1, 0.8);
    }
    if !(live(ctx, 0) || live(ctx, 1)) {
        txt(c, "GATE WITH THE PADS, OR A TRIGGER JACK", r.x + r.w / 2, r.y + r.h / 2 - 2, Face::M14, p.dim, 0, 0.5);
    }
    txt(c, &format!("{} · A {} B {}", ctx.t(FIRMWARE).to_uppercase(), ctx.t(1), ctx.t(6)), r.x + 8, r.y + r.h - 6, Face::M14, p.dim, -1, 0.0);
}

fn channel(c: &mut Canvas, ctx: &Ctx, r: Rect, k: usize) {
    let p = &ctx.pal;
    let col = if k == 0 { p.acc } else { p.acc2 };
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 44);
    grid(c, ctx, area, 4, 2);
    if live(ctx, k) {
        trace(c, &ctx.lanes[k], area, 2.5, col);
    } else {
        txt(c, "GATE IT WITH THE PADS", area.x + area.w / 2, area.y + area.h / 2 + 4, Face::M14, p.dim, 0, 0.0);
    }
    let f = ctx.t(if k == 0 { A_FUNC } else { B_FUNC }).to_uppercase();
    txt(c, &ui_kit_elide(&f, r.w), r.x, r.y + r.h - 22, Face::S14, p.fg, -1, 0.5);
    cap(c, ctx, "LAST 2 S", r.x, r.y + r.h - 4);
}

fn ui_kit_elide(s: &str, w: i32) -> String {
    crate::ui_kit::elide(s, Face::S14, 0.5, w)
}

fn g_a(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    channel(c, ctx, r, 0)
}
fn g_b(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    channel(c, ctx, r, 1)
}

fn g_fw(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for (i, n) in ["STOCK", "DEAD MAN'S CATCH"].iter().enumerate() {
        let on = ctx.step(FIRMWARE) == i;
        let y = r.y + 10 + i as i32 * 34;
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 28.0, if on { p.acc } else { p.chip }, 1.0, N_);
        txt(c, &crate::ui_kit::elide(n, Face::S14, 0.8, r.w - 16), r.x + 10, y + 19, Face::S14, if on { p.on_t } else { p.chip_t }, -1, 0.8);
    }
    cap(c, ctx, "26 FUNCTIONS ON DMC", r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_peaks_own_controls() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::peaks::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let modbus = std::sync::Arc::new(crate::modbus::ModBus::new());
        let mut app = { let _ = &modbus; super::super::peaks::slide_test_app() };
        let dir = std::env::temp_dir().join(format!("peaks-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
