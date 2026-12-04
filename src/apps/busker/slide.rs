//! Busker's slide: HOME is the show at a glance (the set clock, the song and part, what the next stomp does, the
//! chord Shadow hears and the band, the four loops with their heads, the tuner), then one screen per stage of the
//! rig: INPUT, DYNAMICS, AMP, MOD, DELAY, REVERB, then LOOPS, DRUMS, SHADOW, SONG and SAFE. Pictures read what the
//! audio thread reports (`live`), never guesses.

use super::drums::GROOVES;
use super::settings::*;
use super::shared::*;
use super::BuskerApp;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Live, Page, Preset, SlideSpec, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::Ordering::Relaxed;

const N_: Bl = Bl::Normal;

pub const L_HEAD: usize = 0;
pub const L_TRACK: usize = 1;
pub const L_CHROMA: usize = 5;
pub const L_NOTCH: usize = 6;
pub const L_PARTS: usize = 7;
pub const L_STAGE: usize = 8;

pub const H_PHASE: usize = 0;
pub const H_RUN: usize = 1;
pub const H_PART: usize = 2;
pub const H_PEND: usize = 3;
pub const H_ARMED: usize = 4;
pub const H_BPM: usize = 5;
pub const H_BAND: usize = 6;
pub const H_CHORD: usize = 7;
pub const H_CAND: usize = 8;
pub const H_ENDED: usize = 9;
pub const H_SECS: usize = 10;
pub const H_SONG: usize = 11;
pub const H_DONE: usize = 12;
pub const H_TNOTE: usize = 13;
pub const H_TCENTS: usize = 14;
pub const H_LEVEL: usize = 15;
pub const H_PLAYING: usize = 16;
pub const H_BASS: usize = 17;
pub const H_LOCKED: usize = 18;
pub const H_SCENE: usize = 19;
pub const H_INT: usize = 20;
pub const H_SCORE: usize = 21;
pub const H_IN: usize = 22;
pub const H_OUT: usize = 23;
pub const H_GR: usize = 24;
pub const H_HOWL: usize = 25;
pub const H_SHADOW: usize = 26;
pub const H_STYLE: usize = 27;
pub const H_SAFE: usize = 28;
pub const H_TRACK: usize = 29;
pub const H_COUNT: usize = 30;

// a track's lane
pub const K_STATE: usize = 0;
pub const K_POS: usize = 1;
pub const K_SECS: usize = 2;
pub const K_LAYER: usize = 3;
pub const K_HEARD: usize = 4;
pub const K_MUTED: usize = 5;
pub const K_BARS: usize = 6;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1ece2, fg: 0x1e1a14, dim: 0x6e6658, hair: 0xd8d0c0, acc: 0xc2410c, acc2: 0x0f6e64, card: 0xe6dfd1, card2: 0xd8cfbd, chip: 0xe0d8c8, chip_t: 0x1e1a14, on: 0xc2410c, on_t: 0xf1ece2, mid: 0x9a8f7c, core: 0x1e1a14 };
pub const DARK: Pal = Pal { dark: true, bg: 0x0b0a08, fg: 0xf0ebe0, dim: 0x8f8778, hair: 0x221f19, acc: 0xff7a2f, acc2: 0x3fd2c0, card: 0x15130f, card2: 0x221e18, chip: 0x1a1712, chip_t: 0xe2dccf, on: 0xff7a2f, on_t: 0x0b0a08, mid: 0x6a6253, core: 0xf0ebe0 };

static PANELS: [Panel; 12] = [
    Panel { name: "HOME", width: W },
    Panel { name: "INPUT", width: W },
    Panel { name: "DYNAMICS", width: W },
    Panel { name: "AMP", width: W },
    Panel { name: "MOD", width: W },
    Panel { name: "DELAY", width: W },
    Panel { name: "REVERB", width: W },
    Panel { name: "LOOPS", width: W },
    Panel { name: "DRUMS", width: W },
    Panel { name: "SHADOW", width: W },
    Panel { name: "SONG", width: W },
    Panel { name: "SAFE", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 11] = [
    Page { name: "INPUT", note: "What you plug in, and how hot. The tuner always listens; Tuner mute silences the guitar while you tune.", ctrls: &[C_SOURCE, C_GAIN, C_SCENE, C_TMUTE, C_REF], graph: g_input },
    Page { name: "DYNAMICS", note: "The noise gate keeps the hiss out between songs; the compressor evens your picking. Pedalboard pedals.", ctrls: &[C_GATE_T, C_GATE_A, C_COMP_T, C_COMP_A, C_COMP_B], graph: g_dynamics },
    Page { name: "AMP", note: "An amp head or a drive, then a cabinet. Every knob is the pedal's own. The scene keeps what you set.", ctrls: &[C_AMP_T, C_AMP_A, C_AMP_B, C_AMP_C, C_CAB_T], graph: g_amp },
    Page { name: "MOD", note: "Chorus, tremolo, vibe, flanger or vibrato after the amp. Off by default in scene A.", ctrls: &[C_MOD_T, C_MOD_A, C_MOD_B, C_MOD_C], graph: g_mod },
    Page { name: "DELAY", note: "Echoes. A delay that follows tap tempo follows the show's tempo.", ctrls: &[C_DLY_T, C_DLY_A, C_DLY_B, C_DLY_C], graph: g_delay },
    Page { name: "REVERB", note: "The room you wish the street had. Last in the chain, before the loops.", ctrls: &[C_REV_T, C_REV_A, C_REV_B, C_REV_C], graph: g_reverb },
    Page { name: "LOOPS", note: "Four tracks. The first loop sets the tempo; the rest start and end on the bar. Length halves or doubles.", ctrls: &[C_TRACK, C_TLEVEL, C_BARS, C_QUANT], graph: g_loops },
    Page { name: "DRUMS", note: "Eight grooves, each at three strengths. A song part picks the strength; a fill leads into every part.", ctrls: &[C_STYLE, C_KIT, C_TEMPO, C_SWING, C_FILLS], graph: g_drums },
    Page { name: "SHADOW", note: "The band that listens: bass on your chords, drums on your dynamics. Stop playing and it stops.", ctrls: &[C_SHADOW, C_BSTYLE, C_BTONE, C_FOLLOW, C_STOPB, C_SENS], graph: g_shadow },
    Page { name: "SONG", note: "Eight songs, five parts each. Pick a part, then its scene, drums, loops and the track it records.", ctrls: &[C_SONG, C_PART, C_PSCENE, C_PDRUMS, C_PLOOPS, C_PREC], graph: g_song },
    Page { name: "SAFE", note: "Gig safe: a limiter on the mix and a hunter that notches feedback. Clear the notches at a new pitch.", ctrls: &[C_SAFE, C_CEIL, C_HOWL, C_NDEPTH, C_NOTCHES], graph: g_safe },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// stage types are positions: Amp 0..7, Mod 0..5, Delay 0..4, Reverb 0..4; Style 0..7; Shadow 0..3
static PRESETS: [Preset; 6] = [
    pre!("CLEAN", [(C_AMP_T, 1.0 / 7.0), (C_MOD_T, 0.0), (C_DLY_T, 0.0), (C_REV_T, 0.25), (C_STYLE, 0.0), (C_SHADOW, 1.0)]),
    pre!("BLUES", [(C_AMP_T, 2.0 / 7.0), (C_MOD_T, 0.0), (C_DLY_T, 0.5), (C_REV_T, 0.5), (C_STYLE, 2.0 / 7.0), (C_BSTYLE, 2.0 / 3.0)]),
    pre!("ROCK", [(C_AMP_T, 3.0 / 7.0), (C_COMP_T, 0.5), (C_DLY_T, 0.75), (C_REV_T, 0.25), (C_STYLE, 1.0 / 7.0), (C_BSTYLE, 1.0 / 3.0)]),
    pre!("BOSSA", [(C_AMP_T, 5.0 / 7.0), (C_MOD_T, 0.2), (C_DLY_T, 0.0), (C_REV_T, 0.75), (C_STYLE, 3.0 / 7.0), (C_BSTYLE, 1.0 / 3.0)]),
    pre!("REGGAE", [(C_AMP_T, 1.0 / 7.0), (C_MOD_T, 0.4), (C_DLY_T, 0.25), (C_REV_T, 0.5), (C_STYLE, 4.0 / 7.0), (C_BSTYLE, 0.0)]),
    pre!("ALONE", [(C_SHADOW, 0.0), (C_AMP_T, 4.0 / 7.0), (C_DLY_T, 0.25), (C_REV_T, 1.0), (C_STYLE, 6.0 / 7.0)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "busker",
    title: "BUSKER",
    sub: "ONE-PERSON SHOW",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: crate::ui_kit::slide_kit::HERO,
    macros: [C_LIVE, C_LOOPS, C_DRUMS, C_BASS, C_MASTER],
    presets: &PRESETS,
    pages: &PAGES,
};

// ------------------------------------------------------------------------------------------------ what the app reports

pub fn live(a: &BuskerApp) -> Live {
    let st = &a.sh.st;
    let mut head = vec![0.0f32; H_COUNT];
    head[H_PHASE] = st.phase.get();
    head[H_RUN] = st.running.load(Relaxed) as u8 as f32;
    head[H_PART] = st.part.load(Relaxed) as f32;
    head[H_PEND] = st.pending.load(Relaxed) as f32;
    head[H_ARMED] = st.armed.load(Relaxed) as f32;
    head[H_BPM] = a.sh.get(C_TEMPO);
    head[H_BAND] = st.band_on.load(Relaxed) as u8 as f32;
    head[H_CHORD] = st.chord.load(Relaxed) as f32;
    head[H_CAND] = st.candidate.load(Relaxed) as f32;
    head[H_ENDED] = st.ended.load(Relaxed) as u8 as f32;
    head[H_SECS] = a.set_secs();
    head[H_SONG] = a.song() as f32;
    head[H_DONE] = a.songs_done as f32;
    head[H_TNOTE] = a.tuner.map_or(-1.0, |p| p.note as f32);
    head[H_TCENTS] = a.tuner.map_or(0.0, |p| p.cents);
    head[H_LEVEL] = st.level_now.load(Relaxed) as f32;
    head[H_PLAYING] = st.playing.load(Relaxed) as u8 as f32;
    head[H_BASS] = st.bass_note.load(Relaxed) as f32;
    head[H_LOCKED] = st.locked.load(Relaxed) as u8 as f32;
    head[H_SCENE] = a.cur_scene as f32;
    head[H_INT] = st.intensity.get();
    head[H_SCORE] = st.chord_score.get();
    head[H_IN] = st.in_level.get();
    head[H_OUT] = st.out_level.get();
    head[H_GR] = st.limiter_gr.get();
    head[H_HOWL] = st.howl_hz.get();
    head[H_SHADOW] = a.sh.geti(C_SHADOW) as f32;
    head[H_STYLE] = a.sh.geti(C_STYLE) as f32;
    head[H_SAFE] = a.sh.geti(C_SAFE) as f32;
    head[H_TRACK] = a.sh.geti(C_TRACK) as f32;
    let sr = a.sh.rate.get().max(1.0);
    let mut lanes = vec![head];
    for t in 0..TRACKS {
        let len = st.track_len[t].load(Relaxed) as f32;
        lanes.push(vec![
            st.track_state[t].load(Relaxed) as f32,
            st.track_pos[t].get(),
            len / sr,
            st.track_layer[t].load(Relaxed) as u8 as f32,
            st.track_heard[t].load(Relaxed) as u8 as f32,
            st.muted[t].load(Relaxed) as u8 as f32,
            a.track_bars(t),
        ]);
    }
    lanes.push((0..12).map(|i| st.chroma[i].get()).collect());
    lanes.push((0..NNOTCH).map(|i| st.notch_hz[i].get()).collect());
    let song = &a.songs[a.song()];
    lanes.push(song.parts.iter().flat_map(|p| [p.scene as f32, p.drums as f32, p.loops as f32, p.rec as f32]).collect());
    lanes.push(STAGE_T.iter().map(|c| a.sh.get(*c)).collect());
    Live { meters: vec![("In".into(), st.in_level.get()), ("Out".into(), st.out_level.get())], lanes, status: a.status.clone(), running: Some(a.running_now()), ..Default::default() }
}

fn f(ctx: &Ctx, lane: usize, k: usize) -> f32 {
    ctx.lanes.get(lane).and_then(|l| l.get(k)).copied().filter(|x| x.is_finite()).unwrap_or(0.0)
}
fn h(ctx: &Ctx, k: usize) -> f32 {
    f(ctx, L_HEAD, k)
}

/// What the next stomp will do, in words.
pub fn next_stomp(ctx: &Ctx) -> String {
    if h(ctx, H_ENDED) > 0.5 {
        return "STOMP: NEXT SONG".into();
    }
    let armed = h(ctx, H_ARMED) as usize;
    if armed >= TRACKS {
        return "STOMP: END THE SONG".into();
    }
    let st = f(ctx, L_TRACK + armed, K_STATE) as u8;
    let t = armed + 1;
    match st {
        T_EMPTY => format!("STOMP: RECORD T{t}"),
        T_ARMED => format!("T{t} WAITS FOR THE BAR"),
        T_REC => format!("RECORDING T{t}"),
        T_PLAY => format!("STOMP: OVERDUB T{t}"),
        _ => format!("OVERDUB T{t} \u{b7} STOMP: NEXT PART"),
    }
}

fn clock_text(secs: f32) -> String {
    let s = secs.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn meter(c: &mut Canvas, p: &Pal, x: f32, y: f32, w: f32, hgt: f32, v: f32, col: u32) {
    let mut pen = Pen::new(c);
    pen.rect(x, y, w, hgt, p.card2, 1.0, N_);
    pen.rect(x, y, w * v.clamp(0.0, 1.0), hgt, col, 1.0, N_);
}

// ------------------------------------------------------------------------------------------------ HOME

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the set: clock, song, part, and what the stomp does next
    txt(c, "SET", r.x, r.y + 16, Face::M14, p.dim, -1, 1.0);
    txt(c, &clock_text(h(ctx, H_SECS)), r.x, r.y + 58, Face::C46, p.fg, -1, 0.0);
    let part = (h(ctx, H_PART) as usize).min(NPART - 1);
    let song = h(ctx, H_SONG) as usize + 1;
    txt(c, &format!("SONG {song}/{NSONG} \u{b7} {} \u{b7} {} DONE", PARTS[part], h(ctx, H_DONE) as u32), r.x, r.y + 82, Face::S14, p.fg, -1, 0.5);
    let pend = h(ctx, H_PEND) as usize;
    if pend < NPART {
        txt(c, &format!("\u{2192} {} AT THE BAR", PARTS[pend]), r.x, r.y + 102, Face::M14, p.acc2, -1, 0.5);
    }
    txt(c, &next_stomp(ctx), r.x, r.y + 132, Face::C24, p.acc, -1, 0.5);
    // the beat: four dots, the one now lit
    let ph = h(ctx, H_PHASE);
    let run = h(ctx, H_RUN) > 0.5;
    for b in 0..4 {
        let on = run && (ph * 4.0) as usize == b;
        Pen::new(c).disc(r.x as f32 + 7.0 + b as f32 * 20.0, r.y as f32 + 154.0, if b == 0 { 6.0 } else { 5.0 }, if on { p.acc } else { p.hair }, 1.0, N_);
    }
    txt(c, &format!("{:.0} BPM{}", h(ctx, H_BPM), if h(ctx, H_LOCKED) > 0.5 { " \u{b7} LOOPS HOLD IT" } else { "" }), r.x + 90, r.y + 159, Face::M14, p.dim, -1, 0.3);

    // Shadow: the chord it hears and the band
    let x0 = r.x + 300;
    Pen::new(c).rect(x0 as f32 - 12.0, r.y as f32, 1.0, r.h as f32, p.hair, 1.0, N_);
    let mode = h(ctx, H_SHADOW) as usize;
    txt(c, &format!("SHADOW \u{b7} {}", SHADOWS[mode.min(3)]), x0, r.y + 16, Face::M14, p.dim, -1, 1.0);
    let chord = h(ctx, H_CHORD) as i32;
    txt(c, &chord_name(chord), x0, r.y + 64, Face::C46, if chord >= 0 { p.fg } else { p.mid }, -1, 0.0);
    let cand = h(ctx, H_CAND) as i32;
    if cand >= 0 && cand != chord {
        txt(c, &format!("HEARING {}", chord_name(cand)), x0 + 110, r.y + 58, Face::M14, p.dim, -1, 0.3);
    }
    let band = h(ctx, H_BAND) > 0.5;
    let word = if mode == 0 {
        "BAND OFF"
    } else if band {
        "BAND PLAYING"
    } else if h(ctx, H_PLAYING) > 0.5 {
        "JOINS AT THE BAR"
    } else {
        "WAITS FOR YOUR STRUM"
    };
    txt(c, word, x0, r.y + 88, Face::S14, if band { p.acc2 } else { p.dim }, -1, 0.5);
    txt(c, "DYNAMICS", x0, r.y + 112, Face::M14, p.dim, -1, 0.5);
    meter(c, p, (x0 + 78) as f32, (r.y + 102) as f32, 120.0, 10.0, h(ctx, H_INT), p.acc2);
    let lvl = h(ctx, H_LEVEL) as usize;
    txt(c, &format!("DRUMS {}", LEVELS[lvl.min(3)]), x0, r.y + 136, Face::M14, p.dim, -1, 0.5);
    let bn = h(ctx, H_BASS) as i32;
    txt(c, &format!("BASS {}", if bn >= 0 { format!("{}{}", NOTE[(bn % 12) as usize], bn / 12 - 1) } else { "-".into() }), x0 + 110, r.y + 136, Face::M14, p.dim, -1, 0.5);
    let tn = h(ctx, H_TNOTE) as i32;
    let tuner = if tn >= 0 { format!("TUNER {}{} {:+.0}c", NOTE[(tn.rem_euclid(12)) as usize], tn / 12 - 1, h(ctx, H_TCENTS)) } else { "TUNER -".into() };
    txt(c, &tuner, x0, r.y + 160, Face::M14, if tn >= 0 && h(ctx, H_TCENTS).abs() < 5.0 { p.acc2 } else { p.dim }, -1, 0.3);

    // the four loops
    let lx = r.x + 548;
    Pen::new(c).rect(lx as f32 - 12.0, r.y as f32, 1.0, r.h as f32, p.hair, 1.0, N_);
    let armed = h(ctx, H_ARMED) as usize;
    for t in 0..TRACKS {
        let y = r.y + 8 + t as i32 * 40;
        let st = f(ctx, L_TRACK + t, K_STATE) as u8;
        let heard = f(ctx, L_TRACK + t, K_HEARD) > 0.5;
        let w = 160.0;
        txt(c, &format!("{}", t + 1), lx, y + 20, Face::S14, if t == armed { p.acc } else { p.dim }, -1, 0.0);
        let bx = lx as f32 + 18.0;
        {
            let mut pen = Pen::new(c);
            pen.rect(bx, y as f32 + 6.0, w, 20.0, p.card, 1.0, N_);
            match st {
                T_PLAY | T_DUB => {
                    pen.rect(bx, y as f32 + 6.0, w, 20.0, if st == T_DUB { p.acc } else { p.acc2 }, if heard { 0.45 } else { 0.12 }, N_);
                    let x = bx + f(ctx, L_TRACK + t, K_POS).clamp(0.0, 1.0) * w;
                    pen.rect(x - 1.0, y as f32 + 3.0, 2.0, 26.0, p.fg, 1.0, N_);
                }
                T_REC => pen.rect(bx, y as f32 + 6.0, w, 20.0, p.acc, 0.8, N_),
                T_ARMED => pen.ring(bx + w / 2.0, y as f32 + 16.0, 6.0, 2.0, p.acc, 1.0, N_),
                _ => {}
            }
        }
        let info = match st {
            T_EMPTY => "EMPTY".to_string(),
            T_ARMED => "WAIT".to_string(),
            T_REC => format!("{:.1}s", f(ctx, L_TRACK + t, K_SECS)),
            _ => format!("{:.0} BAR", f(ctx, L_TRACK + t, K_BARS).max(1.0)),
        };
        txt(c, &info, (bx + w + 46.0) as i32, y + 21, Face::M14, if f(ctx, L_TRACK + t, K_MUTED) > 0.5 { p.mid } else { p.dim }, 1, 0.0);
    }
}

// ------------------------------------------------------------------------------------------------ the pages' pictures

/// The chain as a row of boxes, the stage being edited lit, the ones holding a pedal filled.
fn chain(c: &mut Canvas, ctx: &Ctx, r: Rect, lit: &[usize]) {
    let p = &ctx.pal;
    let names = ["GATE", "COMP", "AMP", "CAB", "MOD", "DLY", "REV"];
    for s in 0..NSTAGE {
        let col = s % 4;
        let row = s / 4;
        let x = r.x as f32 + col as f32 * 49.0;
        let y = r.y as f32 + 6.0 + row as f32 * 46.0;
        let on = f(ctx, L_STAGE, s) > 0.5;
        let is_lit = lit.contains(&s);
        Pen::new(c).rect(x, y, 44.0, 36.0, if is_lit { p.acc } else if on { p.card2 } else { p.card }, if is_lit && !on { 0.35 } else { 1.0 }, N_);
        txt(c, names[s], x as i32 + 22, y as i32 + 23, Face::C14, if is_lit && on { p.on_t } else if on { p.fg } else { p.mid }, 0, 0.5);
    }
}

fn g_input(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    txt(c, "IN", r.x, r.y + 14, Face::M14, p.dim, -1, 0.5);
    meter(c, p, (r.x + 30) as f32, (r.y + 4) as f32, (r.w - 30) as f32, 12.0, h(ctx, H_IN), if h(ctx, H_IN) > 0.9 { p.acc } else { p.acc2 });
    // the tuner: the note, and a needle across +-50 cents
    let tn = h(ctx, H_TNOTE) as i32;
    let cents = h(ctx, H_TCENTS).clamp(-50.0, 50.0);
    let name = if tn >= 0 { NOTE[tn.rem_euclid(12) as usize].to_string() } else { "-".into() };
    txt(c, &name, r.x + r.w / 2, r.y + 84, Face::C46, if tn >= 0 && cents.abs() < 5.0 { p.acc2 } else { p.fg }, 0, 0.0);
    let (cx, cy) = ((r.x + r.w / 2) as f32, (r.y + 140) as f32);
    Pen::new(c).arc(cx, cy, 44.0, 3.0, PI * 1.2, PI * 1.8, p.hair);
    if tn >= 0 {
        let a = PI * 1.5 + cents / 50.0 * PI * 0.3;
        Pen::new(c).polyline(&[(cx, cy), (cx + 44.0 * a.cos(), cy + 44.0 * a.sin())], 3.0, p.acc, 1.0);
    }
    cap(c, ctx, &format!("TUNER \u{b7} A {}", ctx.t(C_REF)), r.x, r.y + r.h - 4);
}

fn g_dynamics(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    chain(c, ctx, r, &[ST_GATE, ST_COMP]);
    // the compressor's curve: output against input, steeper knee as Comp A rises (a picture of what it does, not a
    // measurement of the pedal)
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 100, r.w, 40);
    let amt = ctx.n(C_COMP_A);
    let on = f(ctx, L_STAGE, ST_COMP) > 0.5;
    plot(c, area, 40, 2.0, if on { p.acc } else { p.mid }, move |u| if u < 0.5 { u } else { 0.5 + (u - 0.5) * (1.0 - 0.8 * amt) });
    cap(c, ctx, &format!("GATE {} \u{b7} COMP {}", ctx.t(C_GATE_T), ctx.t(C_COMP_T)), r.x, r.y + r.h - 4);
}

fn g_amp(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    chain(c, ctx, r, &[ST_AMP, ST_CAB]);
    let p = &ctx.pal;
    // a soft clipper's curve at the first knob's setting (the amp's gain or drive)
    let g = 1.0 + 9.0 * ctx.n(C_AMP_A);
    let area = Rect::new(r.x, r.y + 100, r.w, 40);
    plot(c, area, 60, 2.0, p.acc, move |u| 0.5 + 0.5 * ((u * 2.0 - 1.0) * g).tanh() / g.tanh());
    cap(c, ctx, &ctx.t(C_AMP_T).to_string(), r.x, r.y + r.h - 4);
}

fn g_mod(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    chain(c, ctx, r, &[ST_MOD]);
    let p = &ctx.pal;
    let rate = 1.0 + 6.0 * ctx.n(C_MOD_A);
    let depth = 0.15 + 0.8 * ctx.n(C_MOD_B);
    let t = ctx.secs;
    let area = Rect::new(r.x, r.y + 100, r.w, 40);
    plot(c, area, 60, 2.0, if f(ctx, L_STAGE, ST_MOD) > 0.5 { p.acc2 } else { p.mid }, move |u| 0.5 + 0.5 * depth * (TAU * (u * rate + t * 0.3)).sin());
    cap(c, ctx, &ctx.t(C_MOD_T).to_string(), r.x, r.y + r.h - 4);
}

fn g_delay(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    chain(c, ctx, r, &[ST_DELAY]);
    let p = &ctx.pal;
    let fb = 0.2 + 0.7 * ctx.n(C_DLY_B);
    let gap = 14.0 + 30.0 * ctx.n(C_DLY_A);
    let base = (r.y + 142) as f32;
    let mut x = r.x as f32 + 4.0;
    let mut hgt = 38.0;
    while x < (r.x + r.w) as f32 && hgt > 2.0 {
        Pen::new(c).rect(x, base - hgt, 5.0, hgt, if f(ctx, L_STAGE, ST_DELAY) > 0.5 { p.acc } else { p.mid }, 1.0, N_);
        x += gap;
        hgt *= fb;
    }
    cap(c, ctx, &ctx.t(C_DLY_T).to_string(), r.x, r.y + r.h - 4);
}

fn g_reverb(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    chain(c, ctx, r, &[ST_REVERB]);
    let p = &ctx.pal;
    let decay = 0.5 + 6.0 * ctx.n(C_REV_A);
    let area = Rect::new(r.x, r.y + 100, r.w, 42);
    fill_under(c, area, 50, if f(ctx, L_STAGE, ST_REVERB) > 0.5 { p.acc2 } else { p.mid }, 0.35, move |u| (-u * 8.0 / decay).exp());
    cap(c, ctx, &ctx.t(C_REV_T).to_string(), r.x, r.y + r.h - 4);
}

fn g_loops(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sel = h(ctx, H_TRACK) as usize;
    for t in 0..TRACKS {
        let y = (r.y + 4 + t as i32 * 34) as f32;
        let st = f(ctx, L_TRACK + t, K_STATE) as u8;
        Pen::new(c).rect(r.x as f32, y, r.w as f32, 26.0, p.card2, 1.0, N_);
        if matches!(st, T_PLAY | T_DUB) {
            let w = r.w as f32 * f(ctx, L_TRACK + t, K_POS).clamp(0.0, 1.0);
            Pen::new(c).rect(r.x as f32, y, w, 26.0, if t == sel { p.acc } else { p.acc2 }, 0.55, N_);
        }
        if st == T_REC {
            Pen::new(c).rect(r.x as f32, y, r.w as f32, 26.0, p.acc, 0.8, N_);
        }
        txt(c, &format!("T{} {}", t + 1, T_NAMES[(st as usize).min(4)]), r.x + 6, y as i32 + 18, Face::C14, if t == sel { p.fg } else { p.dim }, -1, 0.5);
    }
    cap(c, ctx, &format!("TRACK {} \u{b7} {}", sel + 1, ctx.t(C_BARS)), r.x, r.y + r.h - 4);
}

fn g_drums(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let style = (h(ctx, H_STYLE) as usize).min(GROOVES.len() - 1);
    let lvl = (h(ctx, H_LEVEL) as usize).clamp(1, 3);
    let lanes = GROOVES[style].levels[lvl - 1];
    let cw = r.w as f32 / 16.0;
    let ph = h(ctx, H_PHASE);
    let run = h(ctx, H_RUN) > 0.5;
    for (row, (_, pat)) in lanes.iter().enumerate().take(5) {
        let y = (r.y + 6 + row as i32 * 24) as f32;
        for (s, ch) in pat.bytes().enumerate() {
            let v = super::drums::vel_of(ch);
            let now = run && (ph * 16.0) as usize == s;
            Pen::new(c).rect(r.x as f32 + s as f32 * cw + 1.0, y, cw - 2.0, 18.0, if v > 0.0 { p.acc } else if now { p.mid } else { p.card2 }, if v > 0.0 { 0.3 + 0.7 * v } else { 1.0 }, N_);
        }
    }
    cap(c, ctx, &format!("{} \u{b7} {}", GROOVES[style].name, LEVELS[lvl]), r.x, r.y + r.h - 4);
}

fn g_shadow(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the twelve pitch classes round a circle, each as loud as the chromagram says; the chord's tones ringed
    let (cx, cy, rad) = ((r.x + r.w / 2) as f32, (r.y + 66) as f32, 54.0);
    let chord = h(ctx, H_CHORD) as i32;
    Pen::new(c).ring(cx, cy, rad, 1.0, p.hair, 1.0, N_);
    for i in 0..12 {
        let a = PI * 1.5 + i as f32 / 12.0 * TAU;
        let (x, y) = (cx + rad * a.cos(), cy + rad * a.sin());
        let v = f(ctx, L_CHROMA, i).clamp(0.0, 1.0);
        let in_chord = chord >= 0 && {
            let root = chord / 4;
            super::analysis::QUALITIES[(chord % 4) as usize].iter().any(|iv| (root + *iv as i32) % 12 == i as i32)
        };
        Pen::new(c).disc(x, y, 3.0 + 9.0 * v, if in_chord { p.acc } else { p.mid }, 0.4 + 0.6 * v, N_);
        if in_chord {
            Pen::new(c).ring(x, y, 13.0, 1.5, p.acc2, 1.0, N_);
        }
    }
    txt(c, &chord_name(chord), cx as i32, cy as i32 + 9, Face::C24, p.fg, 0, 0.0);
    cap(c, ctx, &format!("MATCH {:.0}% \u{b7} PLAY {:.0}%", h(ctx, H_SCORE) * 100.0, h(ctx, H_INT) * 100.0), r.x, r.y + r.h - 4);
}

fn g_song(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let now = h(ctx, H_PART) as usize;
    for k in 0..NPART {
        let y = r.y + 4 + k as i32 * 27;
        let b = k * 4;
        let (scene, drums, loops, rec) = (f(ctx, L_PARTS, b) as usize, f(ctx, L_PARTS, b + 1) as usize, f(ctx, L_PARTS, b + 2) as u8, f(ctx, L_PARTS, b + 3) as usize);
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 23.0, if k == now { p.acc } else { p.card2 }, if k == now { 0.3 } else { 1.0 }, N_);
        txt(c, &PARTS[k][..3.min(PARTS[k].len())], r.x + 4, y + 17, Face::C14, p.fg, -1, 0.5);
        txt(c, SCENES[scene.min(2)], r.x + 44, y + 17, Face::C14, p.dim, -1, 0.0);
        txt(c, &LEVELS[drums.min(3)][..1], r.x + 62, y + 17, Face::C14, p.dim, -1, 0.0);
        txt(c, &mask_text(loops), r.x + 82, y + 17, Face::C14, p.fg, -1, 0.0);
        txt(c, &if rec == 0 { "END".to_string() } else { format!("R{rec}") }, r.x + r.w - 4, y + 17, Face::C14, p.acc2, 1, 0.0);
    }
    cap(c, ctx, &format!("SONG {}", h(ctx, H_SONG) as usize + 1), r.x, r.y + r.h - 4);
}

fn g_safe(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // 100 Hz to 8 kHz on a log axis; the notches as dips, the peak being watched as a dashed mark
    let area = Rect::new(r.x, r.y + 10, r.w, 80);
    Pen::new(c).rect(area.x as f32, area.y as f32 + 30.0, area.w as f32, 2.0, p.hair, 1.0, N_);
    let xf = |hz: f32| area.x as f32 + ((hz / 100.0).max(1.0).log2() / (80.0f32).log2()).clamp(0.0, 1.0) * area.w as f32;
    for i in 0..NNOTCH {
        let hz = f(ctx, L_NOTCH, i);
        if hz > 0.0 {
            let x = xf(hz);
            Pen::new(c).poly(&[(x - 8.0, area.y as f32 + 31.0), (x + 8.0, area.y as f32 + 31.0), (x, area.y as f32 + 70.0)], p.acc, 0.9);
        }
    }
    let watch = h(ctx, H_HOWL);
    if watch > 0.0 {
        let x = xf(watch);
        for k in 0..5 {
            Pen::new(c).rect(x - 1.0, area.y as f32 + k as f32 * 6.0, 2.0, 3.0, p.acc2, 1.0, N_);
        }
    }
    txt(c, "LIMITER", r.x, r.y + 120, Face::M14, p.dim, -1, 0.5);
    let gr = h(ctx, H_GR).clamp(0.0, 1.0);
    meter(c, p, (r.x + 70) as f32, (r.y + 110) as f32, (r.w - 70) as f32, 12.0, 1.0 - gr, p.acc);
    txt(c, "OUT", r.x, r.y + 142, Face::M14, p.dim, -1, 0.5);
    meter(c, p, (r.x + 70) as f32, (r.y + 132) as f32, (r.w - 70) as f32, 12.0, h(ctx, H_OUT), p.acc2);
    cap(c, ctx, &format!("GIG SAFE {}", if h(ctx, H_SAFE) > 0.5 { "ON" } else { "OFF" }), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("busker-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn every_setting_is_on_a_page_or_home() {
        for i in 0..N {
            let on_page = PAGES.iter().any(|p| p.ctrls.contains(&i));
            let macro_ = SPEC.macros.contains(&i);
            assert!(on_page || macro_, "setting {} ({}) is on no screen", i, DEFS[i].label);
        }
    }
}
