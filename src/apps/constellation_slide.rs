//! Constellation's slide, in the "Links" look (flat ink on a pale sky, stars as numbered discs, the lines between them
//! drawn bold where both ends are ringing). HOME is the real sky: the stars of the chosen SKY where they sit, each
//! star joined to the star it follows, the figure faint behind, a star swelling as it pulses and greying when DENSITY
//! leaves it out; beside it the key and scale, the chord now and the four chords MOOD walks through. SKY, HARMONY and
//! SOUND hold the rest. The settings are `constellation.rs`'s own; nothing here changes the sound.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::constellation::engine::{chord_label, KEY_NAMES, SCALES};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The setting indices of `constellation.rs` (a test checks their names).
pub const SKY: usize = 0;
pub const KEY: usize = 1;
pub const SCALE: usize = 2;
pub const MOOD: usize = 3;
pub const PULSE: usize = 4;
pub const DENSITY: usize = 5;
pub const MOTION: usize = 6;
pub const TONE: usize = 7;
pub const SPICE: usize = 8;
pub const SYNC: usize = 9;
pub const LEVEL: usize = 10;
pub const NAMES: [&str; 11] = ["Sky", "Key", "Scale", "Mood", "Pulse", "Density", "Motion", "Tone", "Spice", "Sync", "Level"];

/// What `constellation.rs` puts in `Live::lanes`, one entry per star of the sky (the progression: four degrees).
pub const L_X: usize = 0;
pub const L_Y: usize = 1;
pub const L_PULSE: usize = 2;
pub const L_PLAYS: usize = 3;
pub const L_FROM: usize = 4;
pub const L_ROLE: usize = 5;
pub const L_NOTE: usize = 6;
pub const L_PROG: usize = 7;

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xeceff3, fg: 0x131920, dim: 0x6e7379, hair: 0xc9cdd1, acc: 0x1b58a7, acc2: 0x7a1e8f, card: 0xdde0e4, card2: 0xd0d3d8, chip: 0xdde0e4, chip_t: 0x131920, on: 0x1b58a7, on_t: 0xeceff3, mid: 0x9a9ea3, core: 0x131920 };
pub const DARK: Pal = Pal { dark: true, bg: 0x0b0f13, fg: 0xf1f2f4, dim: 0x909396, hair: 0x303337, acc: 0x4592f7, acc2: 0xd042f0, card: 0x1b1f23, card2: 0x292d30, chip: 0x1b1f23, chip_t: 0xf1f2f4, on: 0x4592f7, on_t: 0x0b0f13, mid: 0x5f6265, core: 0xf1f2f4 };
/// The look's star colours: anchor, chord, sparkle (and a spare).
const COLS_L: [u32; 4] = [0x1b58a7, 0x7a1e8f, 0x935125, 0x279b55];
const COLS_D: [u32; 4] = [0x4592f7, 0xd042f0, 0xea833e, 0x5ff29a];

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "SKY", width: W }, Panel { name: "HARMONY", width: W }, Panel { name: "SOUND", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "SKY", note: "Sky picks the figure: how many stars and which follow which. Density lets stars in or out (the grey ones rest), Pulse is the tempo and how far apart the stars' rates drift.", ctrls: &[SKY, DENSITY, PULSE], graph: g_sky },
    Page { name: "HARMONY", note: "Every note sits in the key and scale. Mood darkens the chords and widens the voicing, Spice is the colour tension brings, Motion how fast the chords move (Still holds one).", ctrls: &[KEY, SCALE, MOOD, SPICE, MOTION], graph: g_chords },
    Page { name: "SOUND", note: "Tone runs from glassy to warm. Sync plays free or follows the device clock. Level is the sky's own volume.", ctrls: &[TONE, LEVEL, SYNC], graph: g_stars },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// The six skies (Sky 0..5): a chip only changes the figure, every other setting stays.
static PRESETS: [Preset; 6] = [
    pre!("TRINE", [(SKY, 0.0)]),
    pre!("KITE", [(SKY, 0.2)]),
    pre!("LYRE", [(SKY, 0.4)]),
    pre!("CRANE", [(SKY, 0.6)]),
    pre!("CROWN", [(SKY, 0.8)]),
    pre!("HARBOUR", [(SKY, 1.0)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "constellation",
    title: "CONSTELLATION",
    sub: "LINKS",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [MOOD, PULSE, DENSITY, MOTION, TONE],
    presets: &PRESETS,
    pages: &PAGES,
};

/// Where the sky is drawn on HOME, and its MOOD bar.
pub const SKY_BOX: Rect = Rect::new(24, 100, 480, 126);
pub const BAR: Rect = Rect::new(32, 236, 464, 22);

fn lane(ctx: &Ctx, k: usize, i: usize) -> f32 {
    ctx.lanes.get(k).and_then(|l| l.get(i)).copied().unwrap_or(0.0)
}

fn count(ctx: &Ctx) -> usize {
    ctx.lanes.first().map(|l| l.len()).unwrap_or(0)
}

fn col(ctx: &Ctx, role: usize) -> u32 {
    (if ctx.pal.dark { COLS_D } else { COLS_L })[role % 4]
}

fn note_name(n: f32) -> String {
    let m = n.round().clamp(0.0, 127.0) as usize;
    format!("{}{}", KEY_NAMES[m % 12], m as i32 / 12 - 1)
}

fn key_scale(ctx: &Ctx) -> (usize, usize) {
    ((ctx.meter("Key").round().max(0.0) as usize).min(11), (ctx.meter("Scale").round().max(0.0) as usize).min(SCALES.len() - 1))
}

/// The sky in a box: the figure faint, each star's line to the star it follows (bold where both ring), the stars.
fn sky(c: &mut Canvas, ctx: &Ctx, r: Rect, size: f32, numbers: bool) {
    let p = &ctx.pal;
    let n = count(ctx);
    let at = |i: usize| (r.x as f32 + 14.0 + lane(ctx, L_X, i).clamp(0.0, 1.0) * (r.w as f32 - 28.0), r.y as f32 + 10.0 + lane(ctx, L_Y, i).clamp(0.0, 1.0) * (r.h as f32 - 20.0));
    // the figure: the stars in order of register
    if n > 1 {
        let pts: Vec<(f32, f32)> = (0..n).map(at).collect();
        Pen::new(c).polyline(&pts, 1.0, p.hair, 1.0);
    }
    // the links
    for i in 0..n {
        let f = lane(ctx, L_FROM, i);
        if f < 0.0 || f as usize >= n {
            continue;
        }
        let j = f as usize;
        let (a, b) = (at(j), at(i));
        let hot = lane(ctx, L_PULSE, i).min(lane(ctx, L_PULSE, j)) > 0.2;
        Pen::new(c).line(a.0, a.1, b.0, b.1, if hot { 4.0 } else { 2.0 }, if hot { p.fg } else { p.mid }, 1.0, N_);
    }
    // the stars
    for i in 0..n {
        let (x, y) = at(i);
        let v = lane(ctx, L_PULSE, i).clamp(0.0, 1.0);
        let plays = lane(ctx, L_PLAYS, i) > 0.5;
        let fill = if plays { col(ctx, lane(ctx, L_ROLE, i) as usize) } else { p.card2 };
        Pen::new(c).disc(x, y, size + v * size * 0.7, fill, 1.0, N_);
        if numbers {
            txt(c, &format!("{}", i + 1), x as i32, y as i32 + 5, Face::M14, if plays { p.on_t } else { p.dim }, 0, 0.0);
        }
    }
}

/// A flat pill (the look's bars and chips).
fn pill(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, col: u32) {
    let r = h / 2.0;
    let w = w.max(h);
    let mut pen = Pen::new(c);
    pen.rect(x + r, y, w - h, h, col, 1.0, N_);
    pen.disc(x + r, y + r, r, col, 1.0, N_);
    pen.disc(x + w - r, y + r, r, col, 1.0, N_);
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    sky(c, ctx, SKY_BOX, 11.0, true);
    // MOOD as the look's bar under the sky
    let b = BAR;
    pill(c, b.x as f32, b.y as f32, b.w as f32, b.h as f32, p.card);
    pill(c, b.x as f32, b.y as f32, b.w as f32 * ctx.n(MOOD), b.h as f32, p.acc);
    let on_bar = ctx.n(MOOD) * b.w as f32 > 110.0;
    txt(c, &format!("MOOD {}", ctx.t(MOOD)), b.x + 12, b.y + 16, Face::M14, if on_bar { p.on_t } else { p.fg }, -1, 0.0);
    // the harmony beside it
    let (key, scale) = key_scale(ctx);
    let rx = 528;
    txt(c, &format!("{} {}", ctx.t(KEY), ctx.t(SCALE)), rx, 124, Face::C24, p.fg, -1, 0.5);
    cap(c, ctx, "KEY \u{b7} SCALE", rx, 142);
    let running = ctx.running.unwrap_or(false);
    let deg = ctx.meter("Deg").round() as i32;
    txt(c, &chord_label(key, scale, deg), rx, 194, Face::C46, if running { p.acc } else { p.fg }, -1, 0.0);
    let pos = ctx.meter("Pos").round().max(0.0) as usize % 4;
    for k in 0..4 {
        let d = ctx.lanes.get(L_PROG).and_then(|l| l.get(k)).copied().unwrap_or(0.0).round() as i32;
        let x = rx + k as i32 * 60;
        let lit = running && k == pos;
        pill(c, x as f32, 206.0, 54.0, 24.0, if lit { p.on } else { p.card });
        txt(c, &chord_label(key, scale, d), x + 27, 223, Face::C14, if lit { p.on_t } else { p.fg }, 0, 0.0);
    }
    let n = count(ctx);
    let act = ctx.meter("Active").round().max(0.0) as usize;
    let state = if running { format!("{} OF {} STARS", act.min(n), n) } else { "PRESS A PAD OR PLAY".into() };
    txt(c, &state, rx, 254, Face::S14, if running { p.acc } else { p.dim }, -1, 0.5);
}

fn g_sky(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    sky(c, ctx, Rect::new(r.x, r.y + 26, r.w, r.h - 50), 8.0, true);
    txt(c, ctx.t(SKY), r.x, r.y + 18, Face::C24, ctx.pal.fg, -1, 0.5);
    cap(c, ctx, &format!("{} STARS", count(ctx)), r.x, r.y + r.h - 4);
}

fn g_chords(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (key, scale) = key_scale(ctx);
    let running = ctx.running.unwrap_or(false);
    let pos = ctx.meter("Pos").round().max(0.0) as usize % 4;
    let rh = (r.h - 28) / 4;
    for k in 0..4 {
        let d = ctx.lanes.get(L_PROG).and_then(|l| l.get(k)).copied().unwrap_or(0.0).round() as i32;
        let y = r.y + k as i32 * rh;
        let lit = running && k == pos;
        pill(c, r.x as f32, y as f32 + 3.0, r.w as f32, rh as f32 - 6.0, if lit { p.on } else { p.card });
        txt(c, &chord_label(key, scale, d), r.x + 14, y + rh / 2 + 5, Face::C16, if lit { p.on_t } else { p.fg }, -1, 0.0);
        txt(c, &format!("{}", d + 1), r.x + r.w - 14, y + rh / 2 + 5, Face::M14, if lit { p.on_t } else { p.dim }, 1, 0.0);
    }
    cap(c, ctx, "THE FOUR CHORDS \u{b7} DEGREE", r.x, r.y + r.h - 4);
}

fn g_stars(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let n = count(ctx).max(1);
    let cw = r.w as f32 / n as f32;
    let base = (r.y + r.h - 44) as f32;
    let hh = (r.h - 50) as f32;
    for i in 0..count(ctx) {
        let x = r.x as f32 + i as f32 * cw;
        let v = lane(ctx, L_PULSE, i).clamp(0.0, 1.0);
        let plays = lane(ctx, L_PLAYS, i) > 0.5;
        Pen::new(c).rect(x + 3.0, base - hh, cw - 6.0, hh, p.card, 1.0, N_);
        Pen::new(c).rect(x + 3.0, base - hh * v.max(0.03), cw - 6.0, hh * v.max(0.03), if plays { col(ctx, lane(ctx, L_ROLE, i) as usize) } else { p.card2 }, 1.0, N_);
        let note = lane(ctx, L_NOTE, i);
        let s = if plays && note > 0.0 { note_name(note) } else { "\u{b7}".into() };
        txt(c, &s, (x + cw / 2.0) as i32, base as i32 + 18, Face::M14, if plays { p.fg } else { p.dim }, 0, 0.0);
    }
    cap(c, ctx, "EACH STAR'S PULSE \u{b7} NOTE", r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    #[test]
    fn the_indices_name_constellations_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::constellation::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_chips_are_the_skies_in_order() {
        for (i, pr) in PRESETS.iter().enumerate() {
            assert_eq!(pr.name, super::super::constellation::engine::SKYS[i].name.to_uppercase());
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        let mut app = super::super::constellation::slide_test_app();
        let dir = std::env::temp_dir().join(format!("constellation-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_tap_on_a_macro_selects_it_and_a_double_tap_puts_it_back() {
        let mut app = super::super::constellation::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("constellation-slide-dt-{}", std::process::id())));
        let text = |a: &dyn App| a.instrument_settings()[MOOD].value.clone();
        let first = text(&app);
        let x = crate::ui_kit::slide_kit::macro_x(0) as f32 + 30.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 30.0;
        // a tap only selects
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(text(&app), first, "a tap leaves the value");
        std::thread::sleep(std::time::Duration::from_millis(450));
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(x + 60.0, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_ne!(text(&app), first, "the drag moved it");
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(text(&app), first, "two taps put it back");
    }

    #[test]
    fn a_sky_chip_changes_only_the_sky() {
        let mut app = super::super::constellation::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("constellation-slide-chip-{}", std::process::id())));
        let before: Vec<String> = app.instrument_settings().into_iter().map(|s| s.value).collect();
        let r = crate::ui_kit::slide_kit::preset_rect(4);
        app.slint_pointer_wide((r.x + 10) as f32, (r.y + 10) as f32, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        app.tick(&crate::app::Input::default());
        let after: Vec<String> = app.instrument_settings().into_iter().map(|s| s.value).collect();
        assert_eq!(after[SKY], "CROWN");
        for i in 1..after.len() {
            assert_eq!(after[i], before[i], "setting {i} stays");
        }
    }

    #[test]
    fn the_stars_swell_as_they_pulse() {
        let mk = |v: f32| Ctx {
            pal: LIGHT,
            label: NAMES.iter().map(|s| s.to_string()).collect(),
            text: vec!["KITE".into(), "C".into(), "DORIAN".into(), "40%".into(), "45%".into(), "70%".into(), "35%".into(), "50%".into(), "SEVENTHS".into(), "FREE".into(), "100%".into()],
            norm: vec![0.2, 0.0, 0.3, 0.4, 0.45, 0.7, 0.35, 0.5, 0.33, 0.0, 0.66],
            stepped: vec![false; 11],
            steps: vec![0; 11],
            meters: vec![("Running".into(), 1.0), ("Active".into(), 3.0), ("Deg".into(), 0.0)],
            lanes: vec![vec![0.2, 0.5, 0.8], vec![0.8, 0.3, 0.5], vec![v; 3], vec![1.0; 3], vec![-1.0, 0.0, 1.0], vec![0.0, 1.0, 2.0], vec![48.0, 60.0, 72.0], vec![0.0, 3.0, 0.0, 4.0]],
            curve: vec![],
            trace: vec![],
            secs: 0.0,
            lit: 0,
            preset: 0,
            status: String::new(),
            running: Some(true),
        };
        let mut a = Canvas::new(W as usize, 432);
        let mut b = Canvas::new(W as usize, 432);
        hero(&mut a, &mk(0.0), HERO);
        hero(&mut b, &mk(1.0), HERO);
        assert!(a.px != b.px, "a pulsing sky draws differently");
    }
}
