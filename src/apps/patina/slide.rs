//! Patina's slide, the "Kassett" look: HOME is the chosen wear large on its own card (its moving drawing filling the
//! box, the name and AGE · B along the bottom), and beside it the bank's eight wears as tiles, each with its own moving
//! drawing; the arrows page the five banks, PADS SET A / B and DEFAULT sit under them. Then PADS, TAPE and ALL FORTY.
//! The settings are `patina.rs`'s own `Params`; nothing here changes the sound.

use super::icons;
use super::wear::{BANKS, CHARS, NCH, PER_BANK};
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::TAU;

// `patina.rs`'s setting indices.
pub const WEAR: usize = 0;
pub const AGE: usize = 1;
pub const AMOUNT: usize = 2;
pub const NOISE: usize = 3;
pub const WOW: usize = 4;
pub const TO: usize = 5;
pub const MORPH: usize = 6;
pub const PAGE: usize = 7;
pub const LEVEL: usize = 8;

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xe8e4da, fg: 0x1d1d1b, dim: 0x6b675e, hair: 0xc9c3b4, acc: 0xa8322a, acc2: 0x2f5d50, card: 0xdcd6c8, card2: 0xcfc8b8, chip: 0xdcd6c8, chip_t: 0x1d1d1b, on: 0xa8322a, on_t: 0xe8e4da, mid: 0x8d887c, core: 0x1d1d1b };
pub const DARK: Pal = Pal { dark: true, bg: 0x181816, fg: 0xefede6, dim: 0x9c998f, hair: 0x34332e, acc: 0xe8604c, acc2: 0x7ac0a4, card: 0x24231f, card2: 0x302f2a, chip: 0x24231f, chip_t: 0xefede6, on: 0xe8604c, on_t: 0x181816, mid: 0x6f6c64, core: 0xefede6 };

static PANELS: [Panel; 4] = [Panel { name: "WEAR", width: W }, Panel { name: "PADS", width: W }, Panel { name: "TAPE", width: W }, Panel { name: "ALL FORTY", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "PADS", note: "The sixteen pads hold a page of the forty, the gentlest bottom left. A pad picks A; L1 and a pad (or PADS SET B) picks B, the wear MORPH crossfades to.", ctrls: &[PAGE, WEAR, TO, MORPH], graph: g_pads },
    Page { name: "TAPE", note: "Noise scales the hiss, Wow the speed error. A hand over the left sensor ages the sound, over the right it morphs to B. CV in: Patina: Amount, Age.", ctrls: &[NOISE, WOW, AMOUNT, LEVEL], graph: g_tape },
    Page { name: "ALL FORTY", note: "All forty wears in their five banks, subtle to extreme. A is filled, B ringed.", ctrls: &[WEAR, TO, AGE, AMOUNT], graph: g_all },
];

const fn bank(b: usize) -> f32 {
    (b * PER_BANK) as f32 / (NCH - 1) as f32
}
static PRESETS: [Preset; 5] = [
    Preset { name: "CLEAN-ISH", vals: &[(WEAR, bank(0))] },
    Preset { name: "LO-FI", vals: &[(WEAR, bank(1))] },
    Preset { name: "VIDEO + TOY", vals: &[(WEAR, bank(2))] },
    Preset { name: "WEIRD", vals: &[(WEAR, bank(3))] },
    Preset { name: "RUIN", vals: &[(WEAR, bank(4))] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "patina",
    title: "PATINA",
    sub: "KASSETT",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [WEAR, AGE, AMOUNT, MORPH, TO],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The wear a control shows (Wear or Morph to), from its position.
pub fn wear_of(ctx: &Ctx, ctrl: usize) -> usize {
    ((ctx.n(ctrl) * (NCH - 1) as f32).round() as usize).min(NCH - 1)
}

// HOME's own keys, in window pixels (the app answers them before the slide does).
pub const CARD: Rect = Rect::new(24, 96, 220, 166);
pub const PREV: Rect = Rect::new(670, 112, 50, 30);
pub const NEXT: Rect = Rect::new(726, 112, 50, 30);
pub const AB: Rect = Rect::new(670, 176, 106, 36);
pub const DEFAULT: Rect = Rect::new(670, 222, 106, 36);
pub fn tile(j: usize) -> Rect {
    Rect::new(256 + (j % 4) as i32 * 103, 116 + (j / 4) as i32 * 74, 99, 70)
}

/// What a finger on HOME's own keys means.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Tile(usize),
    Prev,
    Next,
    Ab,
    Default,
}

pub fn key_at(x: f32, y: f32) -> Option<Key> {
    for j in 0..PER_BANK {
        if tile(j).contains(x, y) {
            return Some(Key::Tile(j));
        }
    }
    [(PREV, Key::Prev), (NEXT, Key::Next), (AB, Key::Ab), (DEFAULT, Key::Default)].into_iter().find(|(r, _)| r.contains(x, y)).map(|(_, k)| k)
}

fn outline(c: &mut Canvas, r: Rect, w: f32, col: u32) {
    let mut p = Pen::new(c);
    let (x, y, ww, hh) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    p.rect(x, y, ww, w, col, 1.0, N_);
    p.rect(x, y + hh - w, ww, w, col, 1.0, N_);
    p.rect(x, y, w, hh, col, 1.0, N_);
    p.rect(x + ww - w, y, w, hh, col, 1.0, N_);
}

fn key(c: &mut Canvas, p: &Pal, r: Rect, label: &str, on: bool) {
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { p.acc } else { p.bg }, 1.0, N_);
    outline(c, r, 1.5, if on { p.acc } else { p.hair });
    txt(c, &ui_kit::elide(label, Face::S14, 0.5, r.w - 8), r.x + r.w / 2, r.y + r.h / 2 + 5, Face::S14, if on { p.on_t } else { p.fg }, 0, 0.5);
}

fn arrow(c: &mut Canvas, p: &Pal, r: Rect, left: bool) {
    key(c, p, r, "", false);
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
    let s = if left { -1.0 } else { 1.0 };
    Pen::new(c).poly(&[(cx + 6.0 * s, cy), (cx - 5.0 * s, cy - 7.0), (cx - 5.0 * s, cy + 7.0)], p.fg, 1.0);
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let t = ctx.secs;
    let (a, b) = (wear_of(ctx, WEAR), wear_of(ctx, TO));
    let vb = (ctx.meter("VB").round().max(0.0) as usize).min(BANKS.len() - 1);
    let set_b = ctx.meter("SETB") > 0.5;
    // the card: the chosen wear's drawing fills it, its name and AGE · B along the bottom
    Pen::new(c).rect(CARD.x as f32, CARD.y as f32, CARD.w as f32, CARD.h as f32, p.card, 1.0, N_);
    outline(c, CARD, 2.0, p.fg);
    icons::draw(c, a, CARD.x as f32 + CARD.w as f32 / 2.0, CARD.y as f32 + 66.0, 112.0, t, p.fg, p.acc, p.card);
    Pen::new(c).rect(CARD.x as f32 + 12.0, (CARD.y + 132) as f32, CARD.w as f32 - 24.0, 1.0, p.hair, 1.0, N_);
    txt(c, &ui_kit::elide(CHARS[a].name, Face::S14, 0.5, 100), CARD.x + 12, CARD.y + 154, Face::S14, p.fg, -1, 0.5);
    txt(c, &ui_kit::elide(&format!("AGE {} \u{b7} B {}", ctx.t(AGE), CHARS[b].name), Face::M14, 0.0, 104), CARD.x + CARD.w - 12, CARD.y + 154, Face::M14, p.dim, 1, 0.0);
    // the bank's eight tiles
    txt(c, &format!("BANK {} OF 5  \u{b7}  {}", vb + 1, BANKS[vb]), 256, 110, Face::S14, p.fg, -1, 0.5);
    for j in 0..PER_BANK {
        let i = vb * PER_BANK + j;
        let r = tile(j);
        let (on, on_b) = (i == a, i == b);
        let fill = if on { p.acc } else { p.bg };
        Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, fill, 1.0, N_);
        outline(c, r, if on_b { 3.0 } else { 1.5 }, if on_b { p.acc2 } else if on { p.acc } else { p.hair });
        let ink = if on { p.on_t } else { p.fg };
        icons::draw(c, i, r.x as f32 + r.w as f32 / 2.0, r.y as f32 + 27.0, 40.0, t + i as f32 * 0.37, ink, if on { p.on_t } else { p.acc }, fill);
        txt(c, &ui_kit::elide(CHARS[i].name, Face::S14, 0.0, r.w - 6), r.x + r.w / 2, r.y + r.h - 8, Face::S14, ink, 0, 0.0);
        if on_b {
            Pen::new(c).rect((r.x + r.w - 22) as f32, (r.y + 4) as f32, 18.0, 18.0, p.acc2, 1.0, N_);
            txt(c, "B", r.x + r.w - 13, r.y + 18, Face::S14, p.bg, 0, 0.0);
        }
    }
    // paging, A / B, default
    arrow(c, p, PREV, true);
    arrow(c, p, NEXT, false);
    for k in 0..BANKS.len() {
        let x = 690.0 + k as f32 * 16.0;
        if k == vb {
            Pen::new(c).disc(x, 158.0, 5.0, p.acc, 1.0, N_);
        } else {
            Pen::new(c).ring(x, 158.0, 4.5, 1.5, p.dim, 1.0, N_);
        }
    }
    key(c, p, AB, if set_b { "PADS SET B" } else { "PADS SET A" }, set_b);
    key(c, p, DEFAULT, "DEFAULT", false);
}

fn g_pads(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (a, b) = (wear_of(ctx, WEAR), wear_of(ctx, TO));
    let page = ((ctx.meter("PAGE").round().max(1.0) as usize) - 1).min(2);
    let (cw, ch) = ((r.w - 6) as f32 / 4.0, (r.h - 24) as f32 / 4.0);
    for k in 0..16 {
        let (row, col) = (k / 4, k % 4);
        let i = page * 16 + crate::pad_order::rank(k);
        let (x, y) = (r.x as f32 + col as f32 * (cw + 2.0), r.y as f32 + row as f32 * (ch + 2.0));
        if i >= NCH {
            Pen::new(c).rect(x, y, cw, ch, p.hair, 0.5, N_);
            continue;
        }
        let on = i == a;
        Pen::new(c).rect(x, y, cw, ch, if on { p.acc } else { p.bg }, 1.0, N_);
        if i == b {
            outline(c, Rect::new(x as i32, y as i32, cw as i32, ch as i32), 2.5, p.acc2);
        }
        icons::draw(c, i, x + cw / 2.0, y + ch / 2.0, ch - 6.0, ctx.secs + i as f32 * 0.37, if on { p.on_t } else { p.fg }, if on { p.on_t } else { p.acc }, if on { p.acc } else { p.bg });
    }
    cap(c, ctx, &ui_kit::elide(&format!("PAGE {} \u{b7} A {}", page + 1, CHARS[a].name), Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}

fn g_tape(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let pos = ctx.meter("POS").clamp(0.0, 1.0);
    for (k, (cx, full)) in [(r.x as f32 + 44.0, 1.0 - pos), (r.x as f32 + r.w as f32 - 44.0, pos)].into_iter().enumerate() {
        let cy = r.y as f32 + 44.0;
        let ang = ctx.meter(if k == 0 { "REEL A" } else { "REEL B" }) * TAU;
        let mut pen = Pen::new(c);
        pen.ring(cx, cy, 36.0, 2.0, p.fg, 1.0, N_);
        pen.disc(cx, cy, 36.0 * (0.35 + 0.6 * full), p.hair, 1.0, N_);
        pen.disc(cx, cy, 8.0, p.bg, 1.0, N_);
        pen.ring(cx, cy, 8.0, 2.0, p.fg, 1.0, N_);
        for s in 0..3 {
            let q = ang + s as f32 * TAU / 3.0;
            pen.line(cx + q.cos() * 8.0, cy + q.sin() * 8.0, cx + q.cos() * 12.0, cy + q.sin() * 12.0, 3.0, p.fg, 1.0, N_);
        }
    }
    let area = Rect::new(r.x, r.y + 92, r.w, r.h - 116);
    Pen::new(c).rect(area.x as f32, (area.y + area.h / 2) as f32, area.w as f32, 1.0, p.hair, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (area.x as f32 + i as f32 / (n - 1) as f32 * area.w as f32, area.y as f32 + area.h as f32 * 0.5 - v.clamp(-1.0, 1.0) * area.h as f32 * 0.45)).collect();
        Pen::new(c).polyline(&pts, 2.0, p.acc, 1.0);
    }
    cap(c, ctx, &format!("OUT \u{b7} SPEED {:.1}%", ctx.meter("SPEED") * 100.0), r.x, r.y + r.h - 2);
}

fn g_all(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (a, b) = (wear_of(ctx, WEAR), wear_of(ctx, TO));
    let (cw, ch) = (r.w as f32 / 8.0, (r.h - 20) as f32 / 5.0);
    for i in 0..NCH {
        let (bk, j) = (i / PER_BANK, i % PER_BANK);
        let (x, y) = (r.x as f32 + j as f32 * cw, r.y as f32 + bk as f32 * ch);
        let on = i == a;
        if on {
            Pen::new(c).rect(x, y, cw - 1.0, ch - 1.0, p.acc, 1.0, N_);
        }
        if i == b {
            outline(c, Rect::new(x as i32, y as i32, cw as i32 - 1, ch as i32 - 1), 2.0, p.acc2);
        }
        icons::draw(c, i, x + cw / 2.0, y + ch / 2.0, cw.min(ch) - 4.0, ctx.secs + i as f32 * 0.37, if on { p.on_t } else { p.fg }, if on { p.on_t } else { p.acc }, if on { p.acc } else { p.bg });
    }
    cap(c, ctx, &ui_kit::elide(CHARS[a].name, Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_patinas_own_settings() {
        for (i, n) in ["Wear", "Age", "Amount", "Noise", "Wow", "Morph to", "Morph", "Page", "Level"].iter().enumerate() {
            assert_eq!(super::super::DEFS[i].label, *n, "control {i}");
        }
        assert_eq!([WEAR, AGE, AMOUNT, NOISE, WOW, TO, MORPH, PAGE, LEVEL], [0, 1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn every_icon_draws_and_moves() {
        for i in 0..NCH {
            let mut a = Canvas::new(64, 64);
            let mut b = Canvas::new(64, 64);
            a.fill(0xffffff);
            b.fill(0xffffff);
            icons::draw(&mut a, i, 32.0, 32.0, 56.0, 0.3, 0x000000, 0xff0000, 0xffffff);
            icons::draw(&mut b, i, 32.0, 32.0, 56.0, 1.9, 0x000000, 0xff0000, 0xffffff);
            let ink = a.px.chunks(4).filter(|p| p[0] < 200 || p[1] < 200).count();
            assert!(ink > 40, "icon {i} draws ({ink} px)");
            assert!(a.px != b.px, "icon {i} moves");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("patina-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_tile_picks_the_wear_and_the_arrows_page_the_banks() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let r = tile(2);
        app.slint_pointer_wide(r.x as f32 + 10.0, r.y as f32 + 10.0, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.instrument_settings()[WEAR].value, CHARS[2].name);
        app.slint_pointer_wide(NEXT.x as f32 + 10.0, NEXT.y as f32 + 10.0, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        let r = tile(1);
        app.slint_pointer_wide(r.x as f32 + 10.0, r.y as f32 + 10.0, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.instrument_settings()[WEAR].value, CHARS[PER_BANK + 1].name);
        // PADS SET B: the next tile is B
        app.slint_pointer_wide(AB.x as f32 + 10.0, AB.y as f32 + 10.0, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        let r = tile(5);
        app.slint_pointer_wide(r.x as f32 + 10.0, r.y as f32 + 10.0, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.instrument_settings()[TO].value, CHARS[PER_BANK + 5].name);
        assert_eq!(app.instrument_settings()[WEAR].value, CHARS[PER_BANK + 1].name);
    }
}
