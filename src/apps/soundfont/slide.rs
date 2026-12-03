//! SoundFont's slide, the "Notrulle" look: HOME is a player-piano roll passing the reading bar; every note played (pad
//! or MIDI) punches a slot that scrolls away to the left, as long as it was held, as high as its pitch. BANK browses the
//! presets and the soundfonts; PERFORM holds the octave, sustain, bend and pan. The settings are `soundfont.rs`'s own;
//! nothing here changes the sound.

use super::*;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1efe9, fg: 0x1f1e1c, dim: 0x73726e, hair: 0xcbc9c4, acc: 0xc23a14, acc2: 0x2a4b8d, card: 0xe0ded9, card2: 0xd4d2cc, chip: 0xe0ded9, chip_t: 0x1f1e1c, on: 0xc23a14, on_t: 0xf1efe9, mid: 0x92918d, core: 0x1f1e1c };
pub const DARK: Pal = Pal { dark: true, bg: 0x151514, fg: 0xf0eee8, dim: 0x989793, hair: 0x3c3c3a, acc: 0xff6a3c, acc2: 0x7aa0e8, card: 0x272625, card2: 0x343332, chip: 0x272625, chip_t: 0xf0eee8, on: 0xff6a3c, on_t: 0x151514, mid: 0x787773, core: 0xf0eee8 };

static PANELS: [Panel; 3] = [Panel { name: "PLAY", width: W }, Panel { name: "BANK", width: W }, Panel { name: "PERFORM", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 2] = [
    Page { name: "BANK", note: "The preset in the loaded bank, the soundfont (the .sf2 files in soundfonts/), the level and the octave.", ctrls: &[C_PRESET, C_LEVEL, C_FONT, C_OCTAVE], graph: g_bank },
    Page { name: "PERFORM", note: "The octave the pads play in, the sustain pedal, the bender (two semitones each way) and the pan.", ctrls: &[C_OCTAVE, C_SUSTAIN, C_BEND, C_PAN], graph: g_perform },
];

static PRESETS: [Preset; 6] = [
    Preset { name: "LOW", vals: &[(C_OCTAVE, 2.0 / 6.0)] },
    Preset { name: "MIDDLE", vals: &[(C_OCTAVE, 0.5)] },
    Preset { name: "HIGH", vals: &[(C_OCTAVE, 4.0 / 6.0)] },
    Preset { name: "SUSTAIN", vals: &[(C_SUSTAIN, 1.0)] },
    Preset { name: "DRY", vals: &[(C_SUSTAIN, 0.0)] },
    Preset { name: "LEFT", vals: &[(C_PAN, 0.0)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "soundfont",
    title: "SOUNDFONT",
    sub: "NOTRULLE",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [C_PRESET, C_FONT, C_LEVEL, C_BEND, C_PAN],
    presets: &PRESETS,
    pages: &PAGES,
};

/// Pixels of paper a second.
const SPEED: f32 = 80.0;

/// The roll in `r`: the reading bar near the right, the slots (lane 0: note, seconds since it began, seconds since it
/// ended or -1 while held) scrolling left of it.
fn roll(c: &mut Canvas, ctx: &Ctx, r: Rect, row: f32) {
    let p = &ctx.pal;
    let bar = (r.x + r.w - 60) as f32;
    // the paper's sprocket holes and its guide lines
    let mut pen = Pen::new(c);
    let off = (ctx.secs * SPEED) % 24.0;
    let mut x = r.x as f32 + 36.0 - off;
    while x < (r.x + r.w - 6) as f32 {
        pen.disc(x, r.y as f32 + 5.0, 2.5, p.hair, 1.0, N_);
        pen.disc(x, (r.y + r.h) as f32 - 5.0, 2.5, p.hair, 1.0, N_);
        x += 24.0;
    }
    for k in 0..=3 {
        let y = (r.y + r.h) as f32 - 12.0 - k as f32 * 12.0 * row;
        if y > r.y as f32 {
            pen.rect(r.x as f32, y, r.w as f32, 1.0, p.hair, 1.0, N_);
        }
    }
    let lane = ctx.lanes.first().cloned().unwrap_or_default();
    for s in lane.chunks(3) {
        if s.len() < 3 {
            break;
        }
        let (n, on, off) = (s[0], s[1], s[2]);
        let held = off < 0.0;
        let x = bar - on * SPEED;
        let w = ((on - if held { 0.0 } else { off }) * SPEED).max(6.0);
        if x + w < r.x as f32 {
            continue;
        }
        let x0 = x.max(r.x as f32);
        let y = (r.y + r.h) as f32 - 12.0 - ((n as i32 - 36).rem_euclid(36)) as f32 * row - row;
        Pen::new(c).rect(x0, y.max(r.y as f32), (x + w - x0).min(bar + 6.0 - x0).max(1.0), row.max(4.0), if held { p.acc } else { p.fg }, 1.0, N_);
    }
    Pen::new(c).rect(bar, r.y as f32, 3.0, r.h as f32, p.acc, 1.0, N_);
}

fn level_bar(c: &mut Canvas, ctx: &Ctx, x: i32, y: i32) {
    let p = &ctx.pal;
    let peak = ctx.meter("peak").clamp(0.0, 1.0);
    let db = if peak > 1e-4 { 20.0 * peak.log10() } else { -60.0 };
    let lvl = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
    Pen::new(c).rect(x as f32, y as f32, 220.0, 6.0, p.card2, 1.0, N_);
    Pen::new(c).rect(x as f32, y as f32, 220.0 * lvl, 6.0, p.acc, 1.0, N_);
    txt(c, &format!("{db:.1} dB"), x + 220, y + 20, Face::M14, p.dim, 1, 0.0);
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    roll(c, ctx, Rect::new(r.x, r.y + 2, 500, r.h - 4), 4.0);
    let x = r.x + 528;
    Pen::new(c).rect(x as f32 - 12.0, r.y as f32 + 4.0, 1.0, r.h as f32 - 8.0, p.hair, 1.0, N_);
    let name = ctx.t(C_PRESET);
    let (pre, num) = name.rsplit_once(' ').unwrap_or((name, ""));
    txt(c, &ui_kit::elide(&pre.to_uppercase(), Face::C24, 1.0, 220), x, r.y + 34, Face::C24, p.acc, -1, 1.0);
    txt(c, &ui_kit::elide(&format!("PRESET {num}"), Face::M14, 0.3, 220), x, r.y + 58, Face::M14, p.fg, -1, 0.3);
    let font = ctx.t(C_FONT);
    let font = font.rsplit_once(' ').map(|(a, _)| a).unwrap_or(font);
    txt(c, &ui_kit::elide(&font.to_uppercase(), Face::M14, 0.3, 220), x, r.y + 80, Face::M14, p.dim, -1, 0.3);
    let voices = ctx.meter("voices").max(0.0).round() as i32;
    txt(c, &ui_kit::elide(&format!("{voices} VOICES \u{b7} OCT {} \u{b7} SUS {}", ctx.t(C_OCTAVE), ctx.t(C_SUSTAIN).to_uppercase()), Face::M14, 0.3, 220), x, r.y + 102, Face::M14, p.dim, -1, 0.3);
    if !ctx.status.is_empty() {
        txt(c, &ui_kit::elide(&ctx.status, Face::M14, 0.0, 220), x, r.y + 124, Face::M14, p.acc, -1, 0.0);
    }
    level_bar(c, ctx, x, r.y + r.h - 22);
}

/// The neighbouring presets the app reports (meters named `preset:<n> <name>`, 1 for the chosen one).
fn bank_lines(ctx: &Ctx) -> Vec<(String, bool)> {
    ctx.meters.iter().filter_map(|(n, v)| n.strip_prefix("preset:").map(|s| (s.to_string(), *v > 0.5))).collect()
}

fn g_bank(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let names = bank_lines(ctx);
    for (k, (l, on)) in names.iter().enumerate() {
        let y = r.y + 2 + k as i32 * 20;
        if *on {
            Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 19.0, p.acc, 1.0, N_);
        }
        txt(c, &ui_kit::elide(l, Face::M14, 0.0, r.w - 8), r.x + 4, y + 15, Face::M14, if *on { p.on_t } else { p.fg }, -1, 0.0);
    }
    if names.is_empty() {
        txt(c, "NO BANK LOADED", r.x, r.y + 40, Face::M14, p.dim, -1, 0.0);
    }
    roll(c, ctx, Rect::new(r.x, r.y + r.h - 30, r.w, 28), 0.6);
}

fn g_perform(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // seven octaves, the pads' one lit
    let oct = (ctx.n(C_OCTAVE) * 6.0).round() as i32;
    let kw = r.w as f32 / 7.0;
    for k in 0..7 {
        let on = k == oct;
        Pen::new(c).rect(r.x as f32 + k as f32 * kw, (r.y + 8) as f32, kw - 3.0, 46.0, if on { p.acc } else { p.card }, 1.0, N_);
        txt(c, &format!("{:+}", k - 3), (r.x as f32 + k as f32 * kw + kw / 2.0) as i32, r.y + 74, Face::C14, p.dim, 0, 0.0);
    }
    // the sustain pedal
    let sus = ctx.n(C_SUSTAIN) > 0.5;
    Pen::new(c).rect(r.x as f32, (r.y + 92) as f32, 60.0, 22.0, if sus { p.acc } else { p.card2 }, 1.0, N_);
    txt(c, "SUS", r.x + 30, r.y + 108, Face::C14, if sus { p.on_t } else { p.fg }, 0, 0.5);
    // bend and pan, each a track and a mark
    for (k, (name, i)) in [("BEND", C_BEND), ("PAN", C_PAN)].into_iter().enumerate() {
        let y = (r.y + 96 + k as i32 * 36) as f32;
        let x0 = (r.x + 80) as f32;
        let w = (r.w - 80) as f32;
        Pen::new(c).rect(x0, y + 6.0, w, 3.0, p.card2, 1.0, N_);
        Pen::new(c).rect(x0 + w / 2.0 - 0.5, y, 1.0, 15.0, p.hair, 1.0, N_);
        Pen::new(c).rect(x0 + ctx.n(i) * (w - 6.0), y - 2.0, 6.0, 19.0, p.acc, 1.0, N_);
        txt(c, name, r.x + 74, y as i32 + 13, Face::C14, p.dim, 1, 0.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("soundfont-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_pad_punches_the_roll_a_preset_sets_the_octave_and_a_double_tap_resets() {
        use crate::app::{App, Input};
        use crate::ui_kit::slide_kit::{macro_x, preset_rect, MACRO_Y};
        let mut app = super::super::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("soundfont-slide-b-{}", std::process::id())));
        app.tick(&Input { grid: std::array::from_fn(|i| i == 0), ..Default::default() });
        let lane = app.slide_live().lanes[0].clone();
        assert_eq!(lane.len(), 3, "one slot");
        assert!(lane[2] < 0.0, "still held");
        app.tick(&Input::default());
        assert!(app.slide_live().lanes[0][2] >= 0.0, "and closed on release");
        let r = preset_rect(2);
        app.slint_pointer_wide(r.x as f32 + 20.0, r.y as f32 + 10.0, 0.0);
        app.tick(&Input::default());
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.octave(), 1);
        app.kit_set_norm(C_LEVEL, 0.3);
        let (x, y) = (macro_x(2) as f32 + 60.0, MACRO_Y as f32 + 30.0);
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert!((app.level() - 0.3).abs() < 1e-6, "a tap only selects");
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert!((app.level() - 0.8).abs() < 1e-6, "a double tap is the default");
    }
}
