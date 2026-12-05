//! Tectonic's slide, the "Strata" look: HOME is the last minute of the plates' movement laid down as rock layers
//! (cutoff, wavetable, drive and sub, the newest at the right), with the tension rising in a column beside them and
//! the note, the cutoff and the evolution clock. A touch on the layers is a quake; the platter on HOME scrubs the
//! evolution clock. SOURCE, FILTER, EVOLVE, MOVES, PLAY, PULSE and WEIGHT hold every other setting. The controls are
//! Tectonic's own settings in menu order (`mod.rs`), so a slider's index is the setting's.

use super::*;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

const N_: Bl = Bl::Normal;

// What `slide_live` puts in `Live::lanes`.
const L_PLATES: usize = 5;
const L_DESTS: usize = 6;
const L_HEAD: usize = 7;
const L_PAT: usize = 8;
const H_TENSION: usize = 0;
const H_QUAKE: usize = 1;
const H_TIME: usize = 2;
const H_CUT: usize = 3;
const H_NOTE: usize = 4;
const H_STEP: usize = 5;
const H_GATE: usize = 6;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xece5d8, fg: 0x201a14, dim: 0x6e6456, hair: 0xd6cdbd, acc: 0xb4461a, acc2: 0x2f6b5e, card: 0xe1d8c8, card2: 0xd2c8b6, chip: 0xdcd2c1, chip_t: 0x201a14, on: 0xb4461a, on_t: 0xece5d8, mid: 0x9a8f7d, core: 0x201a14 };
pub const DARK: Pal = Pal { dark: true, bg: 0x0c0a08, fg: 0xece3d2, dim: 0x8a7f6e, hair: 0x241e18, acc: 0xe0662a, acc2: 0x7fb3a6, card: 0x15110d, card2: 0x1f1913, chip: 0x1a1511, chip_t: 0xd8cfbf, on: 0xe0662a, on_t: 0x0c0a08, mid: 0x5e5446, core: 0xece3d2 };

static PANELS: [Panel; 8] = [
    Panel { name: "HOME", width: W },
    Panel { name: "SOURCE", width: W },
    Panel { name: "FILTER", width: W },
    Panel { name: "EVOLVE", width: W },
    Panel { name: "MOVES", width: W },
    Panel { name: "PLAY", width: W },
    Panel { name: "PULSE", width: W },
    Panel { name: "WEIGHT", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 7] = [
    Page { name: "SOURCE", note: "Wave morphs a band-limited wavetable, Blend mixes it with three spread saws, FM adds a sine layer at Ratio.", ctrls: &[P_WAVE, P_BLEND, P_DETUNE, P_FM, P_RATIO], graph: g_source },
    Page { name: "FILTER", note: "A ladder filter. Env opens it on every note for Decay; Touch is how much pad pressure opens and drives it.", ctrls: &[P_RESO, P_ENV, P_DECAY, P_SLOPE, P_TOUCH], graph: g_filter },
    Page { name: "EVOLVE", note: "Eight slow plates move the sound. Rate speeds them, Chaos favours the Lorenz pair, Fault quakes when tension is full.", ctrls: &[P_RATE, P_CHAOS, P_RESTART, P_SEED, P_FAULT], graph: g_evolve },
    Page { name: "MOVES", note: "How far the plates push each part of the sound, all scaled by Drift on HOME.", ctrls: &[P_MV_WAVE, P_MV_WAVE + 1, P_MV_WAVE + 2, P_MV_WAVE + 3, P_MV_WAVE + 4, P_MV_SUB], graph: g_moves },
    Page { name: "PLAY", note: "The pads are bass keys in the scale from Root, lowest at the bottom left. Voices above one is paraphonic.", ctrls: &[P_ROOT, P_SCALE, P_VOICES, P_GLIDE, P_ATTACK, P_RELEASE], graph: g_play },
    Page { name: "PULSE", note: "START runs the mode: a drone, a 16-step pattern from the held key, or an arpeggio of the held keys.", ctrls: &[P_MODE, P_PATTERN, P_DENSITY, P_SLIDES, P_ACCENTS, P_STEP], graph: g_pulse },
    Page { name: "WEIGHT", note: "Below Mono the sound is one channel; width lives only above it. A limiter keeps it under full scale.", ctrls: &[P_MONO, P_WIDTH, P_MV_WIDTH, P_GROWL, P_LEVEL, P_PRESET], graph: g_weight },
];

macro_rules! chip {
    ($n:expr, $i:expr) => {
        Preset { name: $n, vals: &[(P_PRESET, $i as f32 / (N_PRESETS - 1) as f32)] }
    };
}

// A chip sets the Preset setting; the app loads the whole sound when it sees it change. Seven chips fit; the other
// presets are on WEIGHT's Preset slider.
static CHIPS: [Preset; 7] = [chip!("CONTINENT", 0), chip!("SUBDUCT", 1), chip!("MAGMA", 2), chip!("FAULT", 3), chip!("BEDROCK", 4), chip!("PANGAEA", 5), chip!("AFTERSHOCK", 6)];

pub static SPEC: SlideSpec = SlideSpec {
    key: "tectonic",
    title: "TECTONIC",
    sub: "STRATA",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [P_PRESSURE, P_DRIFT, P_CUTOFF, P_DRIVE, P_WEIGHT],
    presets: &CHIPS,
    pages: &PAGES,
};

fn f(ctx: &Ctx, lane: usize, k: usize) -> f32 {
    ctx.lanes.get(lane).and_then(|l| l.get(k)).copied().filter(|x| x.is_finite()).unwrap_or(0.0)
}

fn note_text(n: f32) -> String {
    if n < 0.0 {
        "-".into()
    } else {
        crate::apps::szyk_kit::note_name(n.round().clamp(0.0, 127.0) as u8)
    }
}

// ------------------------------------------------------------------------------------------------ HOME

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 4, 540, r.h - 8);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    // four layers stacked from the bottom: each one's thickness is its destination's movement
    let cols = [p.acc, p.acc2, p.mid, p.dim];
    let hist = ctx.lanes.first().map_or(0, |l| l.len());
    let n = HISTORY;
    let mut base: Vec<f32> = vec![(area.y + area.h - 4) as f32; n];
    for layer in 0..4 {
        let mut top = Vec::with_capacity(n);
        for i in 0..n {
            let k = i as isize - (n as isize - hist as isize);
            let v = if k >= 0 { f(ctx, layer, k as usize) } else { 0.0 };
            top.push(base[i] - (10.0 + 18.0 * (v + 1.0)));
        }
        let x = |i: usize| area.x as f32 + 4.0 + i as f32 / (n - 1) as f32 * (area.w - 8) as f32;
        let mut pts: Vec<(f32, f32)> = (0..n).step_by(3).map(|i| (x(i), top[i])).collect();
        pts.extend((0..n).step_by(3).rev().map(|i| (x(i), base[i])));
        Pen::new(c).poly(&pts, cols[layer], if layer < 2 { 0.75 } else { 0.55 });
        base = top;
    }
    for (i, name) in ["CUTOFF", "WAVE", "DRIVE", "SUB"].iter().enumerate() {
        txt(c, name, area.x + 10 + i as i32 * 66, area.y + 20, Face::C14, cols[i], -1, 0.6);
    }
    // the tension column, and a quake as a flash over it
    let (tx, ty, th) = (r.x + 556, r.y + 8, r.h - 16);
    let tension = f(ctx, L_HEAD, H_TENSION).clamp(0.0, 1.0);
    let quake = f(ctx, L_HEAD, H_QUAKE).clamp(0.0, 1.0);
    {
        let mut pen = Pen::new(c);
        pen.rect(tx as f32, ty as f32, 18.0, th as f32, p.card2, 1.0, N_);
        pen.rect(tx as f32, ty as f32 + th as f32 * (1.0 - tension), 18.0, th as f32 * tension, p.acc, 1.0, N_);
        if quake > 0.02 {
            pen.rect(r.x as f32, r.y as f32, 540.0, r.h as f32, p.acc, 0.35 * quake, N_);
        }
    }
    let x = r.x + 588;
    txt(c, "TENSION", x, r.y + 22, Face::S14, p.dim, -1, 0.8);
    txt(c, &format!("{:.0}%", tension * 100.0), x, r.y + 48, Face::C24, p.fg, -1, 0.0);
    txt(c, &note_text(f(ctx, L_HEAD, H_NOTE)), x, r.y + 84, Face::C24, p.acc, -1, 0.0);
    let hz = f(ctx, L_HEAD, H_CUT);
    txt(c, &format!("{hz:.0} HZ"), x, r.y + 106, Face::M14, p.dim, -1, 0.4);
    let t = f(ctx, L_HEAD, H_TIME);
    txt(c, &format!("T {}:{:02}", (t / 60.0) as u32, (t % 60.0) as u32), x, r.y + 128, Face::M14, p.dim, -1, 0.4);
    let word = if quake > 0.3 {
        "QUAKE"
    } else if ctx.running == Some(true) {
        "RUNNING"
    } else if f(ctx, L_HEAD, H_GATE) > 0.5 {
        "SOUNDING"
    } else {
        "TOUCH TO QUAKE"
    };
    txt(c, word, x, r.y + 152, Face::S14, if quake > 0.3 { p.acc } else { p.acc2 }, -1, 0.6);
}

// ------------------------------------------------------------------------------------------------ the pages

/// One cycle of the wavetable where Wave stands, with the frame's name.
fn g_source(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let t = dsp::tables();
    let pos = ctx.n(P_WAVE);
    let mut osc = dsp::Morph::default();
    let n = 120;
    let dt = 1.0 / n as f32;
    let fm = ctx.n(P_FM) * 3.0;
    let ratio = RATIOS[ctx.step(P_RATIO).min(4)];
    let vals: Vec<f32> = (0..n).map(|_| osc.tick(t, dt * 0.999, pos, fm, ratio)).collect();
    let mid = (r.y + 64) as f32;
    Pen::new(c).rect(r.x as f32, mid, r.w as f32, 1.0, p.hair, 1.0, N_);
    let pts: Vec<(f32, f32)> = vals.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, mid - v * 52.0)).collect();
    Pen::new(c).polyline(&pts, 2.5, p.acc, 1.0);
    // the saw stack's spread: three ticks around the centre
    let spread = ctx.n(P_DETUNE);
    for k in [-1.0f32, 0.0, 1.0] {
        let x = (r.x + r.w / 2) as f32 + k * (6.0 + 50.0 * spread);
        Pen::new(c).rect(x - 1.5, (r.y + 124) as f32, 3.0, 14.0, p.acc2, 0.4 + 0.6 * ctx.n(P_BLEND), N_);
    }
    cap(c, ctx, &format!("{} \u{b7} BLEND {}", ctx.t(P_WAVE).to_uppercase(), ctx.t(P_BLEND)), r.x, r.y + r.h - 4);
}

/// The ladder's response at the Cutoff setting: |1 / ((1 + s)^4 + k)| on a log axis, 20 Hz to 20 kHz.
fn g_filter(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let fc = cutoff_hz(ctx.n(P_CUTOFF) * 100.0);
    let k = 4.0 * ctx.n(P_RESO) * 0.97;
    let order = if ctx.step(P_SLOPE) == 0 { 4 } else { 2 };
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 32);
    grid(c, ctx, area, 3, 4);
    let resp = move |u: f32| {
        let hz = 20.0 * 1000f32.powf(u);
        let w = hz / fc;
        // (1 + jw)^n
        let (mut re, mut im) = (1.0f32, 0.0f32);
        for _ in 0..order {
            let (a, b) = (re - im * w, im + re * w);
            re = a;
            im = b;
        }
        let kk = if order == 4 { k } else { k * 0.5 };
        let mag = (1.0 + 0.7 * kk) / ((re + kk).powi(2) + im * im).sqrt();
        ((20.0 * mag.max(1e-5).log10() + 48.0) / 66.0).clamp(0.0, 1.0)
    };
    fill_under(c, area, 80, p.acc, 0.2, resp);
    plot(c, area, 80, 2.5, p.acc, resp);
    cap(c, ctx, &format!("{} \u{b7} {}", ctx.t(P_CUTOFF), ctx.t(P_SLOPE)), r.x, r.y + r.h - 4);
}

/// The eight plates now, each a dot on its own line.
fn g_evolve(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for k in 0..plates::N {
        let y = (r.y + 8 + k as i32 * 17) as f32;
        let v = f(ctx, L_PLATES, k).clamp(-1.0, 1.0);
        let cx = (r.x + 70) as f32 + (r.w - 80) as f32 * 0.5;
        let half = (r.w - 80) as f32 * 0.5;
        Pen::new(c).rect(cx - half, y, half * 2.0, 1.0, p.hair, 1.0, N_);
        let lz = plates::LORENZ.contains(&k);
        Pen::new(c).disc(cx + v * half, y, 5.0, if lz { p.acc } else { p.acc2 }, 1.0, N_);
        txt(c, plates::NAMES[k], r.x, y as i32 + 5, Face::C14, p.dim, -1, 0.2);
    }
    cap(c, ctx, &format!("RATE {} \u{b7} CHAOS {}", ctx.t(P_RATE), ctx.t(P_CHAOS)), r.x, r.y + r.h - 4);
}

/// Where each destination is pushed now: a bar from the centre, as long as its movement times its depth.
fn g_moves(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let drift = ctx.n(P_DRIFT);
    let depth = |d: usize| match d {
        plates::D_WIDTH => ctx.n(P_MV_WIDTH),
        plates::D_VOWEL => 0.6,
        _ => ctx.n(P_MV_WAVE + d),
    };
    for d in 0..plates::ND {
        let y = (r.y + 6 + d as i32 * 17) as f32;
        let cx = (r.x + 64) as f32 + (r.w - 70) as f32 * 0.5;
        let half = (r.w - 70) as f32 * 0.5;
        let v = (f(ctx, L_DESTS, d) * depth(d) * drift).clamp(-1.0, 1.0);
        Pen::new(c).rect(cx - half, y + 4.0, half * 2.0, 1.0, p.hair, 1.0, N_);
        let (x0, w) = if v >= 0.0 { (cx, v * half) } else { (cx + v * half, -v * half) };
        Pen::new(c).rect(x0, y, w.max(2.0), 9.0, p.acc, 1.0, N_);
        txt(c, plates::DEST_NAMES[d], r.x, y as i32 + 10, Face::C14, p.dim, -1, 0.2);
    }
    cap(c, ctx, &format!("DRIFT {}", ctx.t(P_DRIFT)), r.x, r.y + r.h - 4);
}

/// The 16 pads and the notes they play (bottom-left lowest), the sounding one lit.
fn g_play(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let root = crate::song_key::pad_root((24.0 + ctx.n(P_ROOT) * 24.0).round() as u8) as f32;
    let scale = SCALES[ctx.step(P_SCALE).min(5)].1;
    let sounding = f(ctx, L_HEAD, H_NOTE);
    let cell = 34;
    let x0 = r.x + (r.w - 4 * cell) / 2;
    for pad in 0..16 {
        let note = root + engine::degree(scale, crate::pad_order::rank(pad) as i32);
        let (x, y) = (x0 + (pad % 4) as i32 * cell, r.y + 2 + (pad / 4) as i32 * cell);
        let lit = (note - sounding).abs() < 0.5;
        Pen::new(c).rect(x as f32, y as f32, (cell - 4) as f32, (cell - 4) as f32, if lit { p.acc } else { p.card2 }, 1.0, N_);
        let name = note_text(note);
        txt(c, name.trim_end_matches(|ch: char| ch.is_ascii_digit() || ch == '-'), x + (cell - 4) / 2, y + 21, Face::C14, if lit { p.on_t } else { p.fg }, 0, 0.0);
    }
    cap(c, ctx, &format!("{} {}", ctx.t(P_ROOT), ctx.t(P_SCALE).to_uppercase()), r.x, r.y + r.h - 4);
}

/// The 16 steps: a bar per gate at its degree, a link for a slide, a dot for an accent, the playing step marked.
fn g_pulse(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let bw = r.w as f32 / 16.0;
    let base = (r.y + 116) as f32;
    let now = f(ctx, L_HEAD, H_STEP);
    Pen::new(c).rect(r.x as f32, base, r.w as f32, 1.0, p.hair, 1.0, N_);
    for i in 0..16 {
        let x = r.x as f32 + i as f32 * bw;
        let gate = f(ctx, L_PAT, i * 4) > 0.5;
        let deg = f(ctx, L_PAT, i * 4 + 1);
        let slide = f(ctx, L_PAT, i * 4 + 2) > 0.5;
        let acc = f(ctx, L_PAT, i * 4 + 3) > 0.5;
        // the step just played is one behind the counter
        let playing = now >= 0.0 && ((now as usize + 15) % 16) == i;
        if gate {
            let h = 20.0 + (deg + 7.0).clamp(0.0, 21.0) * 4.0;
            Pen::new(c).rect(x + 1.0, base - h, bw - 3.0, h, if playing { p.fg } else { p.acc }, if acc { 1.0 } else { 0.6 }, N_);
            if slide {
                Pen::new(c).rect(x + bw - 3.0, base - h + 2.0, 4.0, 3.0, p.acc2, 1.0, N_);
            }
            if acc {
                Pen::new(c).disc(x + bw / 2.0 - 1.0, base + 9.0, 3.0, p.acc2, 1.0, N_);
            }
        } else {
            Pen::new(c).rect(x + 1.0, base - 3.0, bw - 3.0, 3.0, if playing { p.fg } else { p.hair }, 1.0, N_);
        }
    }
    cap(c, ctx, &format!("{} \u{b7} {} \u{b7} {}", ctx.t(P_MODE).to_uppercase(), ctx.t(P_PATTERN), ctx.t(P_STEP)), r.x, r.y + r.h - 4);
}

/// The crossover: the low band (mono) and the high band (stereo, as wide as Width), 20 Hz to 2 kHz.
fn g_weight(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let fc = 40.0 + ctx.n(P_MONO) * 210.0;
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 32);
    grid(c, ctx, area, 2, 4);
    let lr4 = move |u: f32, high: bool| {
        let hz = 20.0 * 100f32.powf(u);
        let w = (hz / fc).powi(4);
        // a Butterworth pair squared: |LP|^2 = 1 / (1 + w^4) per section pair, |HP|^2 = w^4 / (1 + w^4)
        if high { w / (1.0 + w) } else { 1.0 / (1.0 + w) }
    };
    let width = ctx.n(P_WIDTH);
    fill_under(c, area, 60, p.acc2, 0.15 + 0.35 * width, move |u| lr4(u, true));
    plot(c, area, 60, 2.5, p.acc2, move |u| lr4(u, true));
    plot(c, area, 60, 2.5, p.acc, move |u| lr4(u, false));
    let x = area.x as f32 + (fc / 20.0).log(100.0) * area.w as f32;
    Pen::new(c).rect(x - 1.0, area.y as f32, 2.0, area.h as f32, p.fg, 1.0, N_);
    cap(c, ctx, &format!("MONO BELOW {}", ctx.t(P_MONO)), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_on_the_slide_once() {
        let mut seen = vec![0; NP];
        for m in SPEC.macros {
            seen[m] += 1;
        }
        for pg in SPEC.pages {
            for c in pg.ctrls {
                seen[*c] += 1;
            }
        }
        for (i, n) in seen.iter().enumerate() {
            assert_eq!(*n, 1, "setting {} ({}) is on the slide {n} times", i, DEFS[i].label);
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        let mut app = super::super::tests::app();
        let dir = std::env::temp_dir().join(format!("tectonic-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn crate::app::App, &SPEC, &dir);
    }
}
