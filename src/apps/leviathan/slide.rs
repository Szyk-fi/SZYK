//! Leviathan's slide: HOME is the creature itself (the six layers as they sound, the output, the score, the platter's
//! speed), then one screen per layer and three for space, score and playing. Every setting is on one of them.

use super::params::*;
use super::presets;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

const N_: Bl = Bl::Normal;

/// Abyssal blue-black with a bioluminescent teal and an ember for what is lit; the light look is the same hues with
/// the lightness turned over.
pub const DARK: Pal = Pal { dark: true, bg: 0x05080c, fg: 0xe8eef2, dim: 0x8593a0, hair: 0x18222c, acc: 0x2fb3a6, acc2: 0xe8603f, card: 0x0b1219, card2: 0x15202b, chip: 0x0f1922, chip_t: 0xcdd8e0, on: 0x2fb3a6, on_t: 0x05080c, mid: 0x56738a, core: 0xe8eef2 };
pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1f4f6, fg: 0x0c161e, dim: 0x56636f, hair: 0xd5dde3, acc: 0x14786f, acc2: 0xb8361f, card: 0xe4eaee, card2: 0xd5dde3, chip: 0xdde4e9, chip_t: 0x0c161e, on: 0x14786f, on_t: 0xf1f4f6, mid: 0x56738a, core: 0x0c161e };

static PANELS: [Panel; 10] = [
    Panel { name: "HOME", width: W },
    Panel { name: "SUB", width: W },
    Panel { name: "BRAAM", width: W },
    Panel { name: "HORN", width: W },
    Panel { name: "GRIT", width: W },
    Panel { name: "AIR", width: W },
    Panel { name: "IMPACT", width: W },
    Panel { name: "SPACE", width: W },
    Panel { name: "SCORE", width: W },
    Panel { name: "PLAY", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

pub static PAGES: [Page; 9] = [
    Page { name: "SUB", note: "A pure sine (or toward a triangle) at the note. Sub fall drops it over Fall time; Boom makes it the decaying, pitch-kicked 808 sub.", ctrls: &[SUB, SUB_SHAPE, BOOM, SUB_FALL, FALL_TIME], graph: g_sub },
    Page { name: "BRAAM", note: "7 to 16 band-limited saws, spread in pitch and across the stereo field. Size adds up to four more.", ctrls: &[BODY, VOICES, SPREAD, BODY_OCT, ATTACK], graph: g_braam },
    Page { name: "HORN", note: "A four-pole ladder that opens over Open seconds, then the vowel formants that give the brass its bark.", ctrls: &[CUTOFF, RESO, OPEN, ENV_AMT, VOWEL, BARK], graph: g_horn },
    Page { name: "GRIT", note: "Sub and body driven into a soft clipper and a wavefolder, then high-passed: the part small speakers can play.", ctrls: &[GRIT, DRIVE, FOLD, GRIT_HP], graph: g_grit },
    Page { name: "AIR", note: "Band-passed noise that swells with each note. Rise length is the riser before a hit (stick click, or the score).", ctrls: &[AIR, AIR_TONE, SWELL, RISE_LEN], graph: g_air },
    Page { name: "IMPACT", note: "At every note: a sine thump falling from four times Thump to Thump, and a 12 ms noise crack.", ctrls: &[HIT, THUMP, HIT_DECAY, CRACK], graph: g_impact },
    Page { name: "SPACE", note: "The reverb hears nothing below 180 Hz. Below X-over all is mono; Floor is the speaker-safe high-pass.", ctrls: &[REVERB, DECAY, WIDTH, XOVER, FLOOR], graph: g_space },
    Page { name: "SCORE", note: "Hold one pad and the score plays eight long steps from it by itself. Rise puts a riser before each change.", ctrls: &[SCORE, PROG, STEP, CHORD], graph: g_score },
    Page { name: "PLAY", note: "Pads play Root's scale, bottom-left lowest. Pressure opens the filter and grows Size. L1 drops, the platter is the tape.", ctrls: &[ROOT, SCALE, RELEASE, PRESSURE, OUTPUT, PLATTER], graph: g_play },
];

pub static PRESETS: [Preset; 7] = [
    Preset { name: "BRAAM", vals: &presets::BRAAM },
    Preset { name: "SUB DROP", vals: &presets::SUB_DROP },
    Preset { name: "RISER HIT", vals: &presets::RISER_HIT },
    Preset { name: "DRONE BED", vals: &presets::DRONE_BED },
    Preset { name: "808 BOOM", vals: &presets::BOOM_808 },
    Preset { name: "DREAD SCORE", vals: &presets::DREAD_SCORE },
    Preset { name: "HORN STAB", vals: &presets::HORN_STAB },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "leviathan",
    title: "LEVIATHAN",
    sub: "CINEMATIC LOW END",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [SIZE, DREAD, IMPACT, RISE, DROP],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The layer meters' names, in the order the engine publishes them.
const LAYERS: [&str; 6] = ["SUB", "BRAAM", "GRIT", "AIR", "IMPACT", "RISE"];

fn lane(ctx: &Ctx, k: usize) -> &[f32] {
    ctx.lanes.get(k).map(|v| v.as_slice()).unwrap_or(&[])
}

fn bar(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, v: f32, p: &Pal, col: u32) {
    let mut pen = Pen::new(c);
    pen.rect(x, y, w, h, p.card2, 1.0, N_);
    pen.rect(x, y, w * v.clamp(0.0, 1.0), h, col, 1.0, N_);
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the six layers as they sound now
    let layers = lane(ctx, 1);
    for (k, name) in LAYERS.iter().enumerate() {
        let y = r.y + 8 + k as i32 * 26;
        txt(c, name, r.x, y + 15, Face::C14, p.dim, -1, 0.8);
        let v = layers.get(k).copied().unwrap_or(0.0);
        bar(c, (r.x + 64) as f32, (y + 4) as f32, 150.0, 12.0, (v * 2.0).sqrt(), p, if k == 5 { p.acc2 } else { p.acc });
    }
    // the output
    let wave = lane(ctx, 0);
    let box_ = Rect::new(r.x + 236, r.y + 6, 300, r.h - 40);
    Pen::new(c).rect(box_.x as f32, box_.y as f32, box_.w as f32, box_.h as f32, p.card, 1.0, N_);
    if wave.len() > 1 {
        let peak = wave.iter().fold(0.05f32, |m, v| m.max(v.abs()));
        plot(c, box_, wave.len(), 2.0, p.acc, |u| {
            let i = ((u * (wave.len() - 1) as f32) as usize).min(wave.len() - 1);
            0.5 + 0.45 * wave[i] / peak
        });
    }
    let gain = (1.0 - ctx.meter("Limit")).max(1e-4);
    cap(c, ctx, &format!("OUT {}   GLUE {:.1} DB   LIMIT {:.1} DB", db(ctx.meter("Peak")), 0.0 - ctx.meter("Glue") * 24.0 + 0.0, 20.0 * gain.log10() + 0.0), box_.x, r.y + r.h - 12);
    // the score, the platter
    let rx = r.x + 560;
    let step = ctx.meter("Step");
    txt(c, "SCORE", rx, r.y + 18, Face::C14, p.dim, -1, 0.8);
    for k in 0..8 {
        let on = step >= 0.0 && step.round() as usize == k;
        Pen::new(c).rect((rx + k as i32 * 23) as f32, (r.y + 28) as f32, 19.0, 26.0, if on { p.acc2 } else { p.card2 }, 1.0, N_);
    }
    let speed = ctx.meter("Speed");
    txt(c, &format!("TAPE x{:.2}", speed), rx, r.y + 88, Face::C24, if (speed - 1.0).abs() > 0.02 { p.acc2 } else { p.fg }, -1, 0.0);
    txt(c, &format!("{:.0} VOICES", ctx.meter("Voices")), rx, r.y + 116, Face::M14, p.dim, -1, 0.0);
    let hz = ctx.meter("SubHz");
    txt(c, &if hz > 0.0 { format!("SUB {:.1} HZ", hz) } else { "SUB AT REST".into() }, rx, r.y + 138, Face::M14, p.dim, -1, 0.0);
    let rise = ctx.meter("Riser");
    if rise > 0.0 {
        bar(c, rx as f32, (r.y + 150) as f32, 180.0, 8.0, rise, p, p.acc2);
    }
}

fn db(x: f32) -> String {
    if x > 1e-4 {
        format!("{:.1} DB", 20.0 * x.log10())
    } else {
        "-INF".into()
    }
}

fn g_sub(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let fall = ctx.n(SUB_FALL) * 3.0;
    let boom = ctx.n(BOOM);
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 40);
    grid(c, ctx, area, 4, 3);
    // pitch over 8 s (octaves below the note, 3 at the bottom)
    let ft = 0.1 + ctx.n(FALL_TIME) * 7.9;
    plot(c, area, 80, 2.5, p.acc, |u| {
        let t = u * 8.0;
        let x = (t / ft).min(1.0);
        1.0 - fall * (1.0 - (1.0 - x) * (1.0 - x)) / 3.0 - 0.02
    });
    // level (the boom's decay)
    let tau = 0.2 + 2.5 * boom;
    plot(c, area, 80, 1.5, p.acc2, |u| (1.0 - boom) + boom * (-(u * 8.0) / tau).exp());
    cap(c, ctx, "PITCH AND LEVEL OVER 8 S", r.x, r.y + r.h - 4);
}

fn g_braam(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let n = (7.0 + ctx.n(VOICES) * 9.0).round() as usize;
    let spread = ctx.n(SPREAD);
    let cx = (r.x + r.w / 2) as f32;
    // each saw: across = its detune, height = its pan
    for j in 0..n {
        let x = j as f32 / (n - 1) as f32 * 2.0 - 1.0;
        let pan = x * if j % 2 == 0 { 0.9 } else { -0.9 };
        let px = cx + x * spread.max(0.04) * (r.w as f32 * 0.48);
        let py = (r.y + r.h / 2 - 16) as f32 - pan * (r.h as f32 * 0.3);
        Pen::new(c).line(px, (r.y + r.h - 34) as f32, px, py, 2.0, p.acc, 0.8, N_);
        Pen::new(c).disc(px, py, 4.0, p.fg, 1.0, N_);
    }
    cap(c, ctx, &format!("{n} SAWS, {}", ctx.t(SPREAD)), r.x, r.y + r.h - 4);
}

fn g_horn(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 40);
    grid(c, ctx, area, 4, 4);
    let fc = cutoff_hz(ctx.n(CUTOFF));
    let k = 3.6 * ctx.n(RESO);
    let bark = ctx.n(BARK);
    let v = ctx.n(VOWEL);
    // the ladder's magnitude over 20 Hz .. 10 kHz (the linear ladder: |1 / ((1 + s)^4 + k)| with s = j f / fc),
    // plus the formant bumps
    plot(c, area, 120, 2.5, p.acc, |u| {
        let f = 20.0 * 500f32.powf(u);
        let w = f / fc;
        // (1 + jw)^4 + k
        let (mut re, mut im) = (1.0f32, 0.0f32);
        for _ in 0..4 {
            let (a, b) = (re - im * w, im + re * w);
            re = a;
            im = b;
        }
        let mag = 1.0 / ((re + k).powi(2) + im * im).sqrt() * (1.0 + 0.6 * k);
        let mut fm = 0.0;
        for (fk, gk) in [(730.0 + (300.0 - 730.0) * v, 1.0), (1090.0 + (870.0 - 1090.0) * v, 0.4)] {
            fm += gk / (1.0 + ((f / fk).ln() * 6.0).powi(2));
        }
        ((mag + bark * fm).max(1e-3).log10() / 2.0 + 0.6).clamp(0.0, 1.0)
    });
    cap(c, ctx, &format!("{} . VOWEL {}", ctx.t(CUTOFF), ctx.t(VOWEL)), r.x, r.y + r.h - 4);
}

fn g_grit(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 40);
    grid(c, ctx, area, 2, 2);
    let drive = 1.0 + 15.0 * ctx.n(DRIVE);
    let fl = ctx.n(FOLD);
    // the transfer curve, input -1..1
    plot(c, area, 120, 2.5, p.acc, |u| {
        let x = (u * 2.0 - 1.0) * drive * 0.25;
        let y = super::dsp::soft(x) * (1.0 - fl) + super::dsp::fold(x * 0.5 * (1.0 + 3.0 * fl)) * fl;
        0.5 + 0.45 * y
    });
    cap(c, ctx, "IN TO OUT", r.x, r.y + r.h - 4);
}

fn g_air(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 40);
    grid(c, ctx, area, 4, 2);
    // the riser: a time-reversed decay that lands on the hit at the right edge
    fill_under(c, area, 80, p.acc2, 0.35, |u| ((u - 1.0) * 4.0).exp());
    plot(c, area, 80, 2.0, p.acc, |u| (u * 8.0 / (0.05 + ctx.n(SWELL) * 7.95)).min(1.0) * 0.7);
    cap(c, ctx, &format!("RISER {} INTO THE HIT", ctx.t(RISE_LEN)), r.x, r.y + r.h - 4);
}

fn g_impact(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 40);
    grid(c, ctx, area, 4, 2);
    let decay = 0.05 + ctx.n(HIT_DECAY) * 1.95;
    // the thump's wave over its first second: pitch falls fast, level by Hit decay
    let mut ph = 0.0f32;
    let thump = 30.0 + ctx.n(THUMP) * 60.0;
    let pts: Vec<(f32, f32)> = (0..400)
        .map(|i| {
            let t = i as f32 / 400.0;
            let f = thump * (1.0 + 3.0 * (-t / 0.035).exp());
            ph += f / 400.0;
            let y = (ph * std::f32::consts::TAU).sin() * (-t / decay).exp();
            (area.x as f32 + t * area.w as f32, (area.y + area.h / 2) as f32 - y * area.h as f32 * 0.45)
        })
        .collect();
    Pen::new(c).polyline(&pts, 1.5, p.acc, 1.0);
    let crack = ctx.n(CRACK);
    Pen::new(c).rect(area.x as f32, area.y as f32, 6.0, area.h as f32 * crack, p.acc2, 1.0, N_);
    cap(c, ctx, "THE FIRST SECOND", r.x, r.y + r.h - 4);
}

fn g_space(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 40);
    // 10 Hz .. 10 kHz on a log axis: the floor, the mono low band, the wide high band, the reverb's send
    let x_of = |f: f32| area.x as f32 + (f / 10.0).log10() / 3.0 * area.w as f32;
    let floor = 20.0 + ctx.n(FLOOR) * 20.0;
    let xo = 60.0 + ctx.n(XOVER) * 140.0;
    let mut pen = Pen::new(c);
    pen.rect(area.x as f32, area.y as f32, x_of(floor) - area.x as f32, area.h as f32, p.acc2, 0.35, N_);
    pen.rect(x_of(floor), area.y as f32 + area.h as f32 * 0.5, x_of(xo) - x_of(floor), area.h as f32 * 0.5, p.mid, 0.6, N_);
    let wide = ctx.n(WIDTH);
    pen.rect(x_of(xo), area.y as f32 + area.h as f32 * (0.5 - 0.4 * wide), (area.x + area.w) as f32 - x_of(xo), area.h as f32 * (0.5 + 0.4 * wide), p.acc, 0.5, N_);
    pen.rect(x_of(180.0), area.y as f32, 2.0, area.h as f32, p.fg, 0.8, N_);
    drop(pen);
    cap(c, ctx, &format!("FLOOR {}  MONO TO {}", ctx.t(FLOOR), ctx.t(XOVER)), r.x, r.y + r.h - 4);
}

fn g_score(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let prog = &PROGRESSIONS[ctx.step(PROG).min(PROGRESSIONS.len() - 1)];
    let on = ctx.step(SCORE) == 1;
    let at = ctx.meter("Step");
    let names = ["i", "bII", "ii", "III", "iii", "iv", "#iv", "v", "VI", "vi", "VII", "vii"];
    let cw = r.w / 4;
    for (k, (off, minor)) in prog.1.iter().enumerate() {
        let (x, y) = (r.x + (k as i32 % 4) * cw, r.y + 8 + (k as i32 / 4) * 62);
        let lit = on && at >= 0.0 && at.round() as usize == k;
        Pen::new(c).rect(x as f32 + 2.0, y as f32, cw as f32 - 4.0, 54.0, if lit { p.acc2 } else { p.card2 }, 1.0, N_);
        let mut name = names[*off as usize % 12].to_string();
        if *minor {
            name = name.to_lowercase();
        } else {
            name = name.to_uppercase().replace("BII", "bII");
        }
        txt(c, &name, x + cw / 2, y + 36, Face::C24, if lit { p.on_t } else { p.fg }, 0, 0.0);
    }
    cap(c, ctx, &format!("{} . {}", prog.0, if on { "ON" } else { "OFF" }), r.x, r.y + r.h - 4);
}

fn g_play(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let root = 16 + (ctx.n(ROOT) * 24.0).round() as i32;
    let scale = ctx.step(SCALE);
    let s = (r.h - 36).min(r.w) / 4;
    for pad in 0..16 {
        let rank = crate::pad_order::rank(pad);
        let note = root + crate::app::music_scales::degree(scale, rank);
        let (x, y) = (r.x + (pad as i32 % 4) * s, r.y + 4 + (pad as i32 / 4) * s);
        Pen::new(c).rect(x as f32 + 2.0, y as f32 + 2.0, s as f32 - 4.0, s as f32 - 4.0, if rank == 0 { p.acc } else { p.card2 }, 1.0, N_);
        txt(c, &crate::apps::szyk_kit::note_name(note.clamp(0, 127) as u8), x + s / 2, y + s / 2 + 5, Face::C14, if rank == 0 { p.on_t } else { p.fg }, 0, 0.0);
    }
    cap(c, ctx, &format!("{} FROM {}", ctx.t(SCALE), ctx.t(ROOT)), r.x, r.y + r.h - 4);
}
