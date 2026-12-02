//! Duet's slide, the "Eko" look: HOME is two points on a quiet lake. Each note you play sends a ring out from
//! the left one; when it answers, its notes come back as rings from the right one. Beside them, in large type,
//! what it is doing, how it answers and what it hears. ANSWER and VOICE hold the six settings of `duet.rs`.
//! (Max: the text larger, so the hero's words are 24 and 46 px, the graphs' 16 and 24 px.)

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The setting indices of `duet.rs` (a test checks their names).
pub const ROOT: usize = 0;
pub const ANSWER: usize = 1;
pub const WAIT: usize = 2;
pub const OCTAVE: usize = 3;
pub const TONE: usize = 4;
pub const SPACE: usize = 5;
pub const NAMES: [&str; 6] = ["Root", "Answer", "Wait", "Octave", "Tone", "Space"];
const ABOUT: [&str; 5] = ["YOUR PHRASE, AS PLAYED", "A THIRD HIGHER, IN KEY", "UPSIDE DOWN", "BACKWARDS", "YOUR RHYTHM, NEW STEPS"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf3f0ea, fg: 0x1a1816, dim: 0x716e6b, hair: 0xccc9c4, acc: 0x8a3a2a, acc2: 0x3a5a78, card: 0xe2dfd9, card2: 0xd5d2cc, chip: 0xdddad5, chip_t: 0x1a1816, on: 0x8a3a2a, on_t: 0xf3f0ea, mid: 0x918f8b, core: 0x1a1816 };
pub const DARK: Pal = Pal { dark: true, bg: 0x161412, fg: 0xf3efe8, dim: 0x9b9792, hair: 0x3e3b39, acc: 0xe88a70, acc2: 0x8ab4d8, card: 0x282623, card2: 0x353330, chip: 0x2c2a27, chip_t: 0xf3efe8, on: 0xe88a70, on_t: 0x161412, mid: 0x797772, core: 0xf3efe8 };

static PANELS: [Panel; 3] = [Panel { name: "HOME", width: W }, Panel { name: "ANSWER", width: W }, Panel { name: "VOICE", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 2] = [
    Page { name: "ANSWER", note: "Answer is what it makes of your phrase. Wait is how long you must be quiet before it answers. Root sets the key.", ctrls: &[ANSWER, WAIT, ROOT], graph: g_answer },
    Page { name: "VOICE", note: "Octave is where its voice sits against yours. Tone opens its filter; Space is the room it answers in.", ctrls: &[OCTAVE, TONE, SPACE], graph: g_voice },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Answer 0..4 (THIRD .25), Wait 200..2000 ms (800 is .333), Octave -2..2 (0 is .5), Root 36..60, Tone and Space percents.
static PRESETS: [Preset; 6] = [
    pre!("HARMONY", [(ANSWER, 0.25), (WAIT, 0.333), (OCTAVE, 0.5), (TONE, 0.5), (SPACE, 0.4)]),
    pre!("ECHO", [(ANSWER, 0.0), (WAIT, 0.222), (OCTAVE, 0.5), (TONE, 0.6), (SPACE, 0.3)]),
    pre!("MIRROR", [(ANSWER, 0.5), (WAIT, 0.333), (OCTAVE, 0.75), (TONE, 0.5), (SPACE, 0.5)]),
    pre!("BACKWARDS", [(ANSWER, 0.75), (WAIT, 0.444), (OCTAVE, 0.25), (TONE, 0.4), (SPACE, 0.6)]),
    pre!("VARY", [(ANSWER, 1.0), (WAIT, 0.333), (OCTAVE, 0.5), (TONE, 0.7), (SPACE, 0.4)]),
    pre!("PATIENT", [(ANSWER, 0.25), (WAIT, 0.8), (OCTAVE, 0.5), (TONE, 0.3), (SPACE, 0.8)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "duet",
    title: "DUET",
    sub: "EKO",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: HERO,
    macros: [WAIT, ANSWER, ROOT, OCTAVE, TONE],
    presets: &PRESETS,
    pages: &PAGES,
};

// What the app hands over: lanes 0..3 your notes (starts, lengths, pitches), lanes 3..6 its answer's; the meters
// Clock (s into your phrase), At (s into its answer), State (0 waiting, 1 listening, 2 answering), In, Pitch;
// `status` is the source it listens to.
#[derive(Clone, Copy)]
struct Note {
    s: f32,
    l: f32,
    p: f32,
}

fn notes(ctx: &Ctx, base: usize) -> Vec<Note> {
    let lane = |k: usize| ctx.lanes.get(base + k).cloned().unwrap_or_default();
    let (s, l, p) = (lane(0), lane(1), lane(2));
    (0..s.len().min(l.len()).min(p.len())).map(|i| Note { s: s[i], l: l[i], p: p[i] }).collect()
}

fn state(ctx: &Ctx) -> usize {
    (ctx.meter("State").round().max(0.0) as usize).min(2)
}

fn note_name(n: f32) -> String {
    let n = n.round().clamp(0.0, 127.0) as i32;
    format!("{}{}", ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][(n % 12) as usize], n / 12 - 1)
}

/// Rings out from (cx, cy): one per note, as wide as it is old, fading as it spreads; none wider than `max`.
fn rings(c: &mut Canvas, cx: f32, cy: f32, now: f32, list: &[Note], max: f32, col: u32, t: f32) {
    for n in list.iter().rev().take(6) {
        if now < n.s {
            continue;
        }
        let r = (now - n.s) * 60.0 + 4.0;
        if r < max {
            Pen::new(c).ring(cx, cy, r, t, col, 1.0 - r / max * 0.8, N_);
        }
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let st = state(ctx);
    let cy = r.y as f32 + 76.0;
    let (you, it) = (r.x as f32 + 140.0, r.x as f32 + 370.0);
    let max = 76.0;
    // the still water: a hairline between the two points
    Pen::new(c).rect(r.x as f32 + 20.0, cy, 470.0, 1.0, p.hair, 1.0, N_);
    rings(c, you, cy, ctx.meter("Clock"), &notes(ctx, 0), max, p.fg, 1.6);
    if st == 2 {
        rings(c, it, cy, ctx.meter("At"), &notes(ctx, 3), max, p.acc, 2.2);
    }
    // what it hears this moment: a ring as loud as the input
    if st == 1 && ctx.meter("Pitch") > 0.0 {
        Pen::new(c).ring(you, cy, 10.0 + 20.0 * ctx.meter("In").clamp(0.0, 1.0), 2.0, p.acc2, 0.9, N_);
    }
    Pen::new(c).disc(you, cy, 6.0, p.fg, 1.0, N_);
    Pen::new(c).disc(it, cy, 6.0, p.acc, 1.0, N_);
    txt(c, "YOU", you as i32, r.y + r.h - 4, Face::C24, p.fg, 0, 2.0);
    txt(c, "DUET", it as i32, r.y + r.h - 4, Face::C24, p.acc, 0, 2.0);
    // the words, large
    let x = r.x + 520;
    let word = ["WAITING", "LISTENING", "ANSWERING"][st];
    txt(c, word, x, r.y + 52, Face::C46, if st == 2 { p.acc } else { p.fg }, -1, 1.0);
    txt(c, &format!("ANSWER  {}", ctx.t(ANSWER)), x, r.y + 92, Face::C24, p.fg, -1, 1.0);
    let hears = if ctx.meter("Pitch") > 0.0 { note_name(ctx.meter("Pitch")) } else { "\u{2014}".to_string() };
    txt(c, &format!("HEARS  {hears}"), x, r.y + 124, Face::C24, p.dim, -1, 1.0);
    txt(c, &ctx.status, x, r.y + r.h - 4, Face::C16, p.dim, -1, 1.0);
}

/// Notes as bars on a shared time and pitch axis.
fn bars(c: &mut Canvas, list: &[Note], r: Rect, span: f32, lo: f32, hi: f32, col: u32) {
    for n in list {
        let x = r.x as f32 + n.s / span * r.w as f32;
        let w = (n.l / span * r.w as f32).max(4.0);
        let y = r.y as f32 + r.h as f32 - 8.0 - (n.p - lo) / (hi - lo).max(1.0) * (r.h as f32 - 16.0);
        Pen::new(c).rect(x, y, w.min(r.x as f32 + r.w as f32 - x), 7.0, col, 1.0, N_);
    }
}

fn g_answer(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (you, it) = (notes(ctx, 0), notes(ctx, 3));
    let all: Vec<&Note> = you.iter().chain(it.iter()).collect();
    let span = all.iter().map(|n| n.s + n.l).fold(2.0f32, f32::max);
    let lo = all.iter().map(|n| n.p).fold(f32::MAX, f32::min).min(60.0) - 1.0;
    let hi = all.iter().map(|n| n.p).fold(f32::MIN, f32::max).max(lo + 12.0) + 1.0;
    let a = (ctx.step(ANSWER)).min(4);
    txt(c, ctx.t(ANSWER), r.x, r.y + 20, Face::C24, p.acc, -1, 1.0);
    txt(c, ABOUT[a], r.x, r.y + 40, Face::C16, p.dim, -1, 0.5);
    txt(c, "YOU", r.x, r.y + 66, Face::C16, p.fg, -1, 0.5);
    bars(c, &you, Rect::new(r.x + 36, r.y + 48, r.w - 36, 54), span, lo, hi, p.fg);
    txt(c, "DUET", r.x, r.y + 126, Face::C16, p.acc, -1, 0.5);
    bars(c, &it, Rect::new(r.x + 36, r.y + 106, r.w - 36, 54), span, lo, hi, p.acc);
}

fn g_voice(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the five octaves its voice can sit in, the lit one where it is
    let o = ctx.step(OCTAVE);
    for k in 0..5 {
        let y = r.y as f32 + r.h as f32 - 24.0 - k as f32 * 24.0;
        let on = k == o;
        Pen::new(c).rect(r.x as f32 + 70.0, y - 3.0, r.w as f32 - 70.0, if on { 6.0 } else { 1.0 }, if on { p.acc } else { p.hair }, 1.0, N_);
        txt(c, &format!("{:+}", k as i32 - 2), r.x + 40, y as i32 + 8, Face::C24, if on { p.acc } else { p.dim }, 1, 0.0);
    }
    txt(c, &format!("TONE {}  \u{b7}  SPACE {}", ctx.t(TONE), ctx.t(SPACE)), r.x, r.y + 14, Face::C16, p.fg, -1, 0.5);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    #[test]
    fn the_indices_name_duets_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::duet::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        let mut app = super::super::duet::slide_test_app();
        let dir = std::env::temp_dir().join(format!("duet-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_double_tap_on_a_macro_puts_it_back() {
        let mut app = super::super::duet::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("duet-slide-dt-{}", std::process::id())));
        let first = super::super::duet::control_text(WAIT, &app);
        let x = crate::ui_kit::slide_kit::macro_x(0) as f32 + 30.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 30.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(x + 60.0, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_ne!(super::super::duet::control_text(WAIT, &app), first, "the drag moved it");
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(super::super::duet::control_text(WAIT, &app), first, "two taps put it back");
    }
}
