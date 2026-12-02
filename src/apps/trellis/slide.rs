//! Trellis' slide, the "Klaviatur" look: HOME is an upright piano's keybed, three octaves with every tone of the chord
//! now sounding lit (the bass in the second colour); under it, like the fallboard, the chord's name, the key and the
//! play mode, and the holds as round stops. Then KEY, CHORDS, PERFORM, LOOP, SOUND, EFFECTS and BASS. The controls are
//! `trellis`'s own play-kit controls; nothing here changes the sound.

use super::params::*;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xe6e1d6, fg: 0x211d18, dim: 0x706b64, hair: 0xc3beb4, acc: 0xb0402a, acc2: 0x2a5a78, card: 0xd6d1c7, card2: 0xc6c2b8, chip: 0xd6d1c7, chip_t: 0x211d18, on: 0xb0402a, on_t: 0xe6e1d6, mid: 0x8d8980, core: 0x211d18 };
pub const DARK: Pal = Pal { dark: true, bg: 0x1b1917, fg: 0xefe9de, dim: 0x9a968e, hair: 0x413e3b, acc: 0xf07a5a, acc2: 0x7ab4e0, card: 0x2c2a27, card2: 0x3d3a37, chip: 0x2c2a27, chip_t: 0xefe9de, on: 0xf07a5a, on_t: 0x1b1917, mid: 0x7a7771, core: 0xefe9de };

static PANELS: [Panel; 8] = [
    Panel { name: "PLAY", width: W },
    Panel { name: "KEY", width: W },
    Panel { name: "CHORDS", width: W },
    Panel { name: "PERFORM", width: W },
    Panel { name: "LOOP", width: W },
    Panel { name: "SOUND", width: W },
    Panel { name: "EFFECTS", width: W },
    Panel { name: "BASS", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 7] = [
    Page { name: "KEY", note: "Key Lock keeps the pads in the Key and Scale; Transpose moves everything, Chord Style picks how the chords are built.", ctrls: &[C_SCALE, C_KEYLOCK, C_TRANSPOSE, C_STYLE], graph: g_keys },
    Page { name: "CHORDS", note: "Voicing spreads the notes; Extra Notes adds tones; the two holds keep a chord type or extension without holding its pad.", ctrls: &[C_VOICING, C_EXT_ADD, C_TYPE_LATCH, C_EXT_LATCH, C_SINGLE], graph: g_chord },
    Page { name: "PERFORM", note: "How a held chord is played: the play mode and its amount on HOME, the strum's direction, the arp's rate, gate and swing here.", ctrls: &[C_STRUM_DIR, C_ARP_RATE, C_ARP_GATE, C_SWING, C_VEL_SENSE], graph: g_perf },
    Page { name: "LOOP", note: "The looper records what the pads play. Double-tap LOOP for its next step, UNDO to take back the last layer.", ctrls: &[C_LOOP_SYNC, C_BPM, C_QUANT, C_LOOP, C_UNDO], graph: g_loop },
    Page { name: "SOUND", note: "The synth voice: its engine, the filter, the envelope and the level.", ctrls: &[C_ENGINE, C_CUTOFF, C_RES, C_ATTACK, C_RELEASE], graph: g_sound },
    Page { name: "EFFECTS", note: "Pick an effect, then its amount; Reverb and Delay have their own sliders.", ctrls: &[C_FX_SEL, C_FX_AMT, C_FX0, C_FX0 + 1], graph: g_fx },
    Page { name: "BASS", note: "The bass under the chords: on or off, its mode, octave, sound and level.", ctrls: &[C_BASS_MODE, C_BASS_VOICING, C_BASS_SOUND, C_BASS_LEVEL, C_BASS_ON], graph: g_bass },
];

static PRESETS: [Preset; 5] = [
    Preset { name: "PAD", vals: &[(C_PERF_MODE, 0.0), (C_PERF_AMT, 0.3)] },
    Preset { name: "STRUM", vals: &[(C_PERF_MODE, 1.0 / 7.0), (C_PERF_AMT, 0.4)] },
    Preset { name: "ARP", vals: &[(C_PERF_MODE, 2.0 / 7.0), (C_PERF_AMT, 0.5)] },
    Preset { name: "C MAJOR", vals: &[(C_KEY, 0.0), (C_KEYLOCK, 1.0)] },
    Preset { name: "A MINOR", vals: &[(C_KEY, 9.0 / 11.0), (C_KEYLOCK, 1.0), (C_SCALE, 2.0 / 15.0)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "trellis",
    title: "TRELLIS",
    sub: "KLAVIATUR",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [C_SOUND, C_PERF_MODE, C_PERF_AMT, C_KEY, C_LEVEL],
    presets: &PRESETS,
    pages: &PAGES,
};

fn notes(ctx: &Ctx, lane: usize) -> Vec<i32> {
    ctx.lanes.get(lane).map(|l| l.iter().map(|n| *n as i32).collect()).unwrap_or_default()
}

const BLACK: [bool; 12] = [false, true, false, true, false, false, true, false, true, false, true, false];

/// A keybed of `octaves` octaves from `low` (a C) in `r`, chord tones lit; notes outside fold into it.
fn keybed(c: &mut Canvas, ctx: &Ctx, r: Rect, low: i32, octaves: i32, chord: &[i32], bass: &[i32]) {
    let p = &ctx.pal;
    let span = octaves * 12;
    let fold = |n: i32| {
        let mut n = n;
        while n < low {
            n += 12;
        }
        while n >= low + span {
            n -= 12;
        }
        n
    };
    let lit_c: Vec<i32> = chord.iter().map(|n| fold(*n)).collect();
    let lit_b: Vec<i32> = bass.iter().map(|n| fold(*n)).collect();
    let whites = octaves * 7;
    let ww = r.w as f32 / whites as f32;
    let mut wi = 0;
    for k in 0..span {
        if BLACK[(k % 12) as usize] {
            continue;
        }
        let n = low + k;
        let x = r.x as f32 + wi as f32 * ww;
        let col = if lit_b.contains(&n) { p.acc2 } else if lit_c.contains(&n) { p.acc } else { p.bg };
        Pen::new(c).rect(x, r.y as f32, ww - 1.5, r.h as f32, col, 1.0, N_);
        Pen::new(c).rect(x + ww - 1.5, r.y as f32, 1.5, r.h as f32, p.fg, 1.0, N_);
        wi += 1;
    }
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, 2.0, p.fg, 1.0, N_);
    Pen::new(c).rect(r.x as f32, (r.y + r.h - 2) as f32, r.w as f32, 2.0, p.fg, 1.0, N_);
    let mut wi = 0;
    for k in 0..span {
        if !BLACK[(k % 12) as usize] {
            wi += 1;
            continue;
        }
        let n = low + k;
        let x = r.x as f32 + wi as f32 * ww - ww * 0.32;
        let col = if lit_b.contains(&n) { p.acc2 } else if lit_c.contains(&n) { p.acc } else { p.fg };
        Pen::new(c).rect(x, r.y as f32, ww * 0.64, r.h as f32 * 0.6, col, 1.0, N_);
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let (chord, bass) = (notes(ctx, 0), notes(ctx, 1));
    keybed(c, ctx, Rect::new(24, 100, 752, 92), 48, 3, &chord, &bass);
    // the fallboard: the chord's name, key, play mode
    let name = if ctx.status.is_empty() { "\u{2014}" } else { ctx.status.as_str() };
    txt(c, &ui_kit::elide(name, Face::C46, 0.0, 300), 24, 244, Face::C46, p.fg, -1, 0.0);
    let line = format!("{} {} \u{b7} {}", ctx.t(C_KEY), ctx.t(C_SCALE), ctx.t(C_PERF_MODE)).to_uppercase();
    txt(c, &ui_kit::elide(&line, Face::M14, 0.0, 300), 24, 258, Face::M14, p.dim, -1, 0.0);
    // the holds as round stops: triad hold and the four extension bits
    let ext = ctx.step(C_EXT_LATCH);
    let triad = ctx.step(C_TYPE_LATCH);
    let mut stops: Vec<(String, bool)> = vec![("TRI".into(), triad > 0)];
    for (b, n) in ["6", "m7", "M7", "9"].iter().enumerate() {
        stops.push((n.to_string(), ext & (1 << b) != 0));
    }
    stops.push(("LOCK".into(), ctx.n(C_KEYLOCK) > 0.5));
    for (i, (n, on)) in stops.iter().enumerate() {
        let cx = 374.0 + i as f32 * 50.0;
        let cy = 228.0;
        if *on {
            Pen::new(c).disc(cx, cy, 20.0, p.acc, 1.0, N_);
        } else {
            Pen::new(c).ring(cx, cy, 20.0, 1.5, p.fg, 1.0, N_);
        }
        txt(c, n, cx as i32, cy as i32 + 5, Face::C14, if *on { p.on_t } else { p.fg }, 0, 0.0);
    }
    let ls = ctx.meter("LSTATE");
    txt(c, if ls > 0.5 { "LOOP" } else { "" }, 776, 258, Face::C14, p.acc, 1, 0.0);
}

fn g_keys(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    keybed(c, ctx, Rect::new(r.x, r.y + 20, r.w, r.h - 60), 60, 1, &notes(ctx, 0), &[]);
    cap(c, ctx, &ui_kit::elide(&format!("{} {}", ctx.t(C_KEY), ctx.t(C_SCALE)).to_uppercase(), Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}
fn g_chord(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    keybed(c, ctx, Rect::new(r.x, r.y + 20, r.w, r.h - 60), 48, 2, &notes(ctx, 0), &notes(ctx, 1));
    cap(c, ctx, &ui_kit::elide(&ctx.status, Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}
fn g_perf(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let ch = notes(ctx, 0);
    let n = ch.len().max(3);
    let gate = ctx.n(C_ARP_GATE);
    let sw = ctx.n(C_SWING);
    for k in 0..8 {
        let x = r.x as f32 + k as f32 * r.w as f32 / 8.0 + if k % 2 == 1 { sw * 10.0 } else { 0.0 };
        let row = (k % n) as f32;
        let y = r.y as f32 + 10.0 + row * ((r.h as f32 - 50.0) / n as f32);
        Pen::new(c).rect(x, y, (r.w as f32 / 8.0 - 2.0) * (0.15 + 0.85 * gate), 8.0, p.acc, 1.0, N_);
    }
    cap(c, ctx, &ui_kit::elide(&format!("{} \u{b7} {}", ctx.t(C_PERF_MODE), ctx.t(C_ARP_RATE)).to_uppercase(), Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}
fn g_loop(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let prog = ctx.meter("LPROG").clamp(0.0, 1.0);
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + (r.h as f32 - 24.0) / 2.0);
    Pen::new(c).ring(cx, cy, 60.0, 2.0, p.hair, 1.0, N_);
    let a = prog * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    Pen::new(c).line(cx, cy, cx + a.cos() * 60.0, cy + a.sin() * 60.0, 3.0, p.acc, 1.0, N_);
    Pen::new(c).disc(cx, cy, 5.0, p.fg, 1.0, N_);
    cap(c, ctx, &ui_kit::elide(&format!("{} \u{b7} {}", ctx.t(C_LOOP), ctx.t(C_BPM)).to_uppercase(), Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}
fn trace(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let mid = r.y as f32 + r.h as f32 / 2.0;
    Pen::new(c).rect(r.x as f32, mid, r.w as f32, 1.0, p.hair, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, mid - v.clamp(-1.0, 1.0) * r.h as f32 * 0.45)).collect();
        Pen::new(c).polyline(&pts, 1.5, p.acc, 1.0);
    }
}
fn g_sound(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (cut, res) = (ctx.n(C_CUTOFF), ctx.n(C_RES));
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 90);
    plot(c, area, 64, 0.0, p.acc2, |u| {
        let d = (u - cut) * 8.0;
        let bump = res * 0.8 * (-d * d).exp();
        (if u < cut { 0.6 } else { 0.6 - (u - cut) * 3.0 }).max(-0.9) + bump
    });
    trace(c, ctx, Rect::new(r.x, r.y + r.h - 82, r.w, 56));
    cap(c, ctx, &ctx.t(C_ENGINE).to_uppercase(), r.x, r.y + r.h - 2);
}
fn g_fx(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for k in 0..8 {
        let v = ctx.n(C_FX0 + k);
        let y = r.y + 6 + k as i32 * 17;
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 10.0, p.card, 1.0, N_);
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32 * v, 10.0, if ctx.step(C_FX_SEL) == k { p.acc } else { p.mid }, 1.0, N_);
    }
    cap(c, ctx, &ctx.t(C_FX_SEL).to_uppercase(), r.x, r.y + r.h - 2);
}
fn g_bass(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    keybed(c, ctx, Rect::new(r.x, r.y + 20, r.w, r.h - 60), 24, 2, &[], &notes(ctx, 1));
    cap(c, ctx, &ui_kit::elide(&format!("{} \u{b7} {}", ctx.t(C_BASS_MODE), ctx.t(C_BASS_ON)).to_uppercase(), Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_trellis_own_controls() {
        use crate::app::play_kit::PlayHost;
        let app = super::super::slide_test_app();
        for (i, n) in [(C_SOUND, "Sound"), (C_PERF_MODE, "Play Mode"), (C_KEY, "Key"), (C_LEVEL, "Volume"), (C_SCALE, "Scale"), (C_BASS_MODE, "Bass Mode")] {
            assert_eq!(app.kit_label(i), n);
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("trellis-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_tap_selects_and_a_double_tap_puts_back() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let before = app.instrument_settings()[C_LEVEL].value.clone();
        let x = crate::ui_kit::slide_kit::macro_x(4) as f32 + 40.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 40.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.instrument_settings()[C_LEVEL].value, before, "a tap only selects");
        use crate::app::play_kit::PlayHost;
        app.kit_set_norm(C_LEVEL, 0.2);
        assert_ne!(app.instrument_settings()[C_LEVEL].value, before);
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(app.instrument_settings()[C_LEVEL].value, before, "a double tap is the default");
    }
}
