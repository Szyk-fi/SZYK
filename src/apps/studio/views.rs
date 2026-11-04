//! Builds each Studio view as cells and hot areas (see `ui.rs`).

use super::ctl::*;
use super::engine::*;
use super::model::*;
use super::ui::*;
use crate::app::Paint;
use std::sync::atomic::Ordering;

/// Peaks of the clip's sound, kept until the clip changes.
#[derive(Default)]
pub struct WaveCache {
    key: (usize, usize, usize, usize),
    pub peaks: Vec<(f32, f32)>,
}

const COLS: usize = 150;

impl WaveCache {
    pub fn get(&mut self, a: &AudioClip, t: usize, s: usize) -> &[(f32, f32)] {
        let Some(d) = a.data.as_ref() else { return &[] };
        let key = (t, s, std::sync::Arc::as_ptr(d) as usize, d.samples.len());
        if self.key != key {
            self.key = key;
            self.peaks.clear();
            let n = d.samples.len();
            for c in 0..COLS {
                let (lo, hi) = (n * c / COLS, (n * (c + 1) / COLS).max(n * c / COLS + 1).min(n));
                let (mut mn, mut mx) = (0.0f32, 0.0f32);
                // Sparse sampling is plenty for 150 columns.
                let step = ((hi.saturating_sub(lo)) / 64).max(1);
                let mut i = lo;
                while i < hi {
                    let v = d.samples[i];
                    mn = mn.min(v);
                    mx = mx.max(v);
                    i += step;
                }
                self.peaks.push((mn, mx));
            }
        }
        &self.peaks
    }
}

pub fn build(st: &Studio, ui: &Ui, wave: &mut WaveCache) -> B {
    let mut b = B::new();
    b.rect((0.0, 0.0, VW, VH), NONE, NONE, 0.0);
    top_bar(&mut b, st, ui);
    match ui.view {
        View::Session => session(&mut b, st, ui),
        View::Clip => clip(&mut b, st, ui, wave),
        View::Mixer => mixer(&mut b, st, ui),
        View::Arrange => arrange(&mut b, st, ui),
        View::File => file(&mut b, st, ui),
    }
    status_line(&mut b, st, ui);
    if let Some((k, _)) = ui.kb.as_ref() {
        kb_overlay(&mut b, k);
    }
    b
}

/// The name keyboard over everything: only its keys take touches while it is open.
fn kb_overlay(b: &mut B, k: &crate::keyboard::Keyboard) {
    b.hot.clear();
    b.rect((0.0, 0.0, VW, VH), paper(0.97), NONE, 0.0);
    b.text((24.0, 6.0, 736.0, 18.0), &k.title, 12.0, acc(1.0), 0);
    let shown = format!("{}_", k.text());
    b.boxed((24.0, 26.0, 736.0, 44.0), ink(0.07), ink(0.4), &shown, 20.0, ink(1.0), 0, 6.0);
    let (x0, y0, w, h) = (24.0, 78.0, 736.0, 250.0);
    for (i, c) in k.cells().iter().enumerate() {
        let r = (x0 + c.x * w + 1.0, y0 + c.y * h + 1.0, c.w * w - 2.0, c.h * h - 2.0);
        let lit = c.focus || c.on || c.kind == 5;
        let (fill, line, ink_c) = if c.focus { (acc(1.0), acc(1.0), paper(1.0)) } else if lit { (acc(0.25), acc(0.8), ink(1.0)) } else if c.kind == 4 { (ink(0.07), rgb(RED, 0.7), rgb(RED, 1.0)) } else { (ink(0.07), ink(0.28), ink(0.95)) };
        b.boxed(r, fill, line, &c.label, if c.label.chars().count() > 1 { 12.0 } else { 17.0 }, ink_c, 1, 5.0);
        b.hot(r, A::Kb(i as u8));
    }
}

fn top_bar(b: &mut B, st: &Studio, ui: &Ui) {
    let mut x = 0.0;
    for v in View::ALL {
        b.button((x, 0.0, 56.0, 36.0), v.label(), ui.view == v, A::Tab(v));
        x += 58.0;
    }
    let playing = st.clock.running();
    b.button((296.0, 0.0, 44.0, 36.0), if playing { "STOP" } else { "PLAY" }, playing, A::Play);
    b.button_rgb((342.0, 0.0, 40.0, 36.0), "REC", RED, st.arr_rec, A::Rec);
    b.button_rgb((384.0, 0.0, 40.0, 36.0), "OVR", RED, false, A::Ovr);
    b.button((428.0, 0.0, 30.0, 36.0), "-", false, A::BpmDn);
    b.boxed((460.0, 0.0, 52.0, 36.0), ink(0.07), ink(0.28), &format!("{:.1}", st.p.bpm), 13.0, ink(1.0), 1, 5.0);
    b.hot((460.0, 0.0, 52.0, 36.0), A::Tap);
    b.button((514.0, 0.0, 30.0, 36.0), "+", false, A::BpmUp);
    b.button((546.0, 0.0, 50.0, 36.0), st.p.quant.label(), false, A::Quant);
    b.button((598.0, 0.0, 36.0, 36.0), "MET", st.p.metronome, A::Metro);
    b.button((636.0, 0.0, 44.0, 36.0), "UNDO", false, A::Undo);
    b.button((682.0, 0.0, 44.0, 36.0), "REDO", false, A::Redo);
    b.button((728.0, 0.0, 56.0, 36.0), "STOP ALL", false, A::StopAll);
    if !st.hist.can_undo() {
        b.rect((636.0, 0.0, 44.0, 36.0), paper(0.55), NONE, 5.0);
    }
    if !st.hist.can_redo() {
        b.rect((682.0, 0.0, 44.0, 36.0), paper(0.55), NONE, 5.0);
    }
}

fn status_line(b: &mut B, st: &Studio, ui: &Ui) {
    let beat = st.clock.snap().beat;
    let bar = st.p.bar();
    let pos = format!("{}.{}", (beat / bar).floor() as i64 + 1, (beat % bar).floor() as i64 + 1);
    let ci = if st.link.counting_in.load(Ordering::Relaxed) { "  COUNT-IN" } else { "" };
    let lost = if st.link.lost.load(Ordering::Relaxed) > 0 { "  (commands dropped)" } else { "" };
    let right = format!("{pos}  {}  rec {}{ci}{lost}", st.p.sig_label(), if st.p.rec_bars == 0 { "free".to_string() } else { format!("{}b", st.p.rec_bars) });
    b.text((4.0, 340.0, 600.0, 18.0), &st.status, 11.0, ink(0.75), 0);
    b.text((560.0, 340.0, 220.0, 18.0), &right, 11.0, acc(1.0), 2);
    let _ = ui;
}

// ---------------------------------------------------------------- session

fn session(b: &mut B, st: &Studio, ui: &Ui) {
    let top = ui.top_scene();
    let blink = (ui.frame / 12) % 2 == 0;
    for t in 0..TRACKS {
        let x = 4.0 + t as f32 * 76.0;
        let tr = &st.p.tracks[t];
        let c = track_rgb(st, t);
        b.boxed((x, 38.0, 74.0, 36.0), rgb(c, if t == st.sel.0 { 0.55 } else { 0.28 }), if t == st.sel.0 { acc(1.0) } else { NONE }, &clip_name_short(&tr.name, 12), if tr.name.chars().count() > 9 { 8.5 } else { 10.0 }, ink(1.0), 1, 4.0);
        if tr.arm {
            b.rect((x + 3.0, 45.0, 8.0, 8.0), rgb(RED, 1.0), NONE, 4.0);
        }
        b.hot((x, 38.0, 74.0, 36.0), A::Sel(t as u8));
    }
    // Six scene rows of 36 px cells (the touch minimum); UP / DOWN page through the sixteen scenes.
    for r in 0..SESSION_ROWS {
        let s = top + r;
        let y = 76.0 + r as f32 * 38.0;
        for t in 0..TRACKS {
            let x = 4.0 + t as f32 * 76.0;
            let cell = (x, y, 74.0, 36.0);
            let state = st.state(t, s);
            let c = track_rgb(st, t);
            let name = st.p.clip(t, s).map(|c| clip_name_short(&c.name, 9)).unwrap_or_default();
            let armed = st.p.tracks[t].arm;
            match state {
                EMPTY => {
                    b.boxed(cell, ink(0.05), NONE, if armed { "o" } else { "" }, 12.0, rgb(RED, 0.8), 1, 4.0);
                }
                STOPPED => b.boxed(cell, rgb(c, 0.32), NONE, &format!("> {name}"), 10.0, ink(0.95), 0, 4.0),
                QUEUED => b.boxed(cell, rgb(c, if blink { 0.7 } else { 0.4 }), acc(1.0), &format!("> {name}"), 10.0, ink(1.0), 0, 4.0),
                PLAYING | STOP_QUEUED => {
                    b.boxed(cell, rgb(c, 0.95), if state == STOP_QUEUED { acc(1.0) } else { NONE }, &format!("# {name}"), 10.0, paper(1.0), 0, 4.0);
                    let ph = st.link.phase[t].get().clamp(0.0, 1.0);
                    b.rect((x + 2.0, y + 31.0, (70.0 * ph).max(1.0), 3.0), paper(0.6), NONE, 1.0);
                }
                RECORDING => b.boxed(cell, rgb(RED, 0.9), NONE, "REC", 11.0, paper(1.0), 1, 4.0),
                REC_QUEUED => b.boxed(cell, rgb(RED, if blink { 0.35 } else { 0.15 }), rgb(RED, 1.0), "REC...", 10.0, ink(1.0), 1, 4.0),
                _ => b.rect(cell, ink(0.05), NONE, 4.0),
            }
            b.hot(cell, A::Slot(t as u8, s as u8));
        }
        let sc = (612.0, y, 52.0, 36.0);
        let any = (0..TRACKS).any(|t| st.p.clip(t, s).is_some());
        b.boxed(sc, ink(if any { 0.12 } else { 0.05 }), ink(0.25), &format!("> {}", s + 1), 11.0, ink(if any { 1.0 } else { 0.5 }), 1, 4.0);
        b.hot(sc, A::Scene(s as u8));
    }
    for t in 0..TRACKS {
        let r = (4.0 + t as f32 * 76.0, 304.0, 74.0, 36.0);
        let playing = st.link.playing[t].load(Ordering::Relaxed) >= 0;
        b.boxed(r, ink(if playing { 0.16 } else { 0.06 }), ink(0.25), "STOP", 10.0, ink(0.9), 1, 4.0);
        b.hot(r, A::StopTrack(t as u8));
    }
    // The 4x4 window the pads are on.
    let (wt, ws) = ui.win;
    let wy = 76.0 + (ws.saturating_sub(top)) as f32 * 38.0;
    b.rect((2.0 + wt as f32 * 76.0, wy - 1.0, 4.0 * 76.0, 4.0 * 38.0), NONE, acc(0.9), 4.0);
    // The cursor.
    let (ct, cs) = st.sel;
    if cs >= top && cs < top + SESSION_ROWS {
        b.rect((3.0 + ct as f32 * 76.0, 75.0 + (cs - top) as f32 * 38.0, 76.0, 38.0), NONE, ink(0.9), 4.0);
    }
    // The right-hand panel.
    let x = 670.0;
    b.button((x, 38.0, 54.0, 36.0), "EDIT", false, A::Edit);
    b.button((x + 56.0, 38.0, 56.0, 36.0), "NEW", false, A::NewClip);
    b.button_rgb((x, 76.0, 54.0, 36.0), "REC", RED, matches!(st.state(ct, cs), RECORDING | REC_QUEUED), A::RecordSlot);
    b.button((x + 56.0, 76.0, 56.0, 36.0), "DEL", false, A::ClipDel);
    b.button((x, 114.0, 54.0, 36.0), "DUP", false, A::ClipDup);
    b.button((x + 56.0, 114.0, 56.0, 36.0), "STOP", false, A::StopAll);
    b.button((x, 152.0, 54.0, 36.0), "UP", false, A::Page(0, -1));
    b.button((x + 56.0, 152.0, 56.0, 36.0), "DOWN", false, A::Page(0, 1));
    b.button((x, 190.0, 54.0, 36.0), if wt == 0 { "T5-8" } else { "T1-4" }, false, A::Page(if wt == 0 { 1 } else { -1 }, 0));
    b.button((x + 56.0, 190.0, 56.0, 36.0), "CNT-IN", st.p.count_in, A::CountIn);
    b.stepper((x, 228.0, 112.0, 36.0), &st.p.sig_label(), A::Sig(-1), A::Sig(1));
    // The middle of the stepper flips the note value (x/4 <-> x/8).
    b.hot((x + 36.0, 228.0, 40.0, 36.0), A::SigUnit);
    let tr = &st.p.tracks[ct];
    let info = match st.p.clip(ct, cs) {
        Some(c) => format!("T{} S{}\n{}\n{}{}", ct + 1, cs + 1, c.name, if c.is_midi() { "notes" } else { "audio" }, if c.looping { " loop" } else { " one-shot" }),
        None => format!("T{} S{}\nempty\n{}", ct + 1, cs + 1, if tr.arm { "armed: tap to record" } else { "arm in MIXER" }),
    };
    b.text((x, 266.0, 112.0, 64.0), &info, 10.0, ink(0.8), 0);
}

// ------------------------------------------------------------------- clip

fn pitch_name(p: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[(p % 12) as usize], p as i32 / 12 - 1)
}

fn is_black(p: u8) -> bool {
    matches!(p % 12, 1 | 3 | 6 | 8 | 10)
}

fn clip(b: &mut B, st: &Studio, ui: &Ui, wave: &mut WaveCache) {
    let (t, s) = st.sel;
    let Some(c) = st.p.clip(t, s) else {
        b.text((20.0, 120.0, 560.0, 60.0), "No clip selected. Pick one on SESSION, or make a new note clip.", 14.0, ink(0.8), 0);
        b.button((20.0, 190.0, 160.0, 36.0), "BACK TO SESSION", false, A::Tab(View::Session));
        return;
    };
    let tr = &st.p.tracks[t];
    let title = format!("T{} S{}  {}  {}  {:.1} bars", t + 1, s + 1, tr.name, c.name, c.len_beats() / st.p.bar());
    b.text((4.0, 38.0, 600.0, 20.0), &title, 12.0, acc(1.0), 0);
    let px = 612.0;
    let pw = 172.0;
    let mut y = 38.0;
    let row = |y: &mut f32| -> R {
        let r = (px, *y, pw, 32.0);
        *y += 33.0;
        r
    };
    let bar = st.p.bar();
    b.stepper(row(&mut y), &format!("LEN {} bars", (c.len_beats() / bar).round() as i32), A::ClipLen(-1), A::ClipLen(1));
    if let Some(m) = c.as_midi() {
        let nl = NOTE_LENS.iter().position(|v| *v == ui.note_len).unwrap_or(0);
        let nlab = ["1/16", "1/8", "1/4", "1/2", "1 bar"][nl];
        b.stepper(row(&mut y), &format!("NOTE {nlab}"), A::NoteLen(-1), A::NoteLen(1));
        b.stepper(row(&mut y), &format!("VEL {}", ui.vel), A::Vel(-1), A::Vel(1));
        let r = row(&mut y);
        b.button((r.0, r.1, 84.0, r.3), "QUANTIZE", false, A::Quantize);
        b.button((r.0 + 88.0, r.1, 84.0, r.3), "DOUBLE", false, A::Double);
        let r = row(&mut y);
        for (i, (l, a)) in [("-12", A::Transpose(-12)), ("-1", A::Transpose(-1)), ("+1", A::Transpose(1)), ("+12", A::Transpose(12))].into_iter().enumerate() {
            b.button((r.0 + i as f32 * 43.0, r.1, 40.0, r.3), l, false, a);
        }
        let r = row(&mut y);
        b.button((r.0, r.1, 84.0, r.3), "HALVE", false, A::Halve);
        b.button((r.0 + 88.0, r.1, 84.0, r.3), "CLR NOTES", false, A::ClearNotes);
        let _ = m;
    } else if let Some(a) = c.as_audio() {
        let db = 20.0 * a.gain.max(1e-4).log10();
        b.stepper(row(&mut y), &format!("GAIN {db:+.0} dB"), A::Gain(-1), A::Gain(1));
        let r = row(&mut y);
        b.button((r.0, r.1, 84.0, r.3), "REVERSE", a.reverse, A::Reverse);
        b.button((r.0 + 88.0, r.1, 84.0, r.3), "WARP", a.warp, A::Warp);
        let r = row(&mut y);
        b.button((r.0, r.1, 40.0, r.3), "S-", false, A::Trim(0));
        b.button((r.0 + 43.0, r.1, 40.0, r.3), "S+", false, A::Trim(1));
        b.button((r.0 + 89.0, r.1, 40.0, r.3), "E-", false, A::Trim(2));
        b.button((r.0 + 132.0, r.1, 40.0, r.3), "E+", false, A::Trim(3));
        let r = row(&mut y);
        let note = if a.warp { format!("at {:.0} (rec {:.0}) BPM", st.p.bpm, a.src_bpm) } else { "native speed".to_string() };
        b.text(r, &note, 10.0, ink(0.7), 1);
        let r = row(&mut y);
        b.text(r, "warp = resample, pitch follows", 9.0, ink(0.5), 1);
    }
    let r = row(&mut y);
    b.button((r.0, r.1, 84.0, r.3), "LOOP", c.looping, A::Looping);
    let ql = c.quant.map(|q| q.label()).unwrap_or("GLOBAL");
    b.button((r.0 + 88.0, r.1, 84.0, r.3), ql, false, A::ClipQ(1));
    let r = row(&mut y);
    let playing = matches!(st.state(t, s), PLAYING | RECORDING);
    b.button((r.0, r.1, 84.0, r.3), if playing { "STOP" } else { "LAUNCH" }, playing, A::ClipGo);
    b.button((r.0 + 88.0, r.1, 84.0, r.3), "DUP", false, A::ClipDup);
    let r = (px, 38.0 + 33.0 * 8.0, pw, 32.0);
    b.button((r.0, r.1, 84.0, r.3), "DELETE", false, A::ClipDel);
    if c.is_midi() {
        b.button((r.0 + 88.0, r.1, 84.0, r.3), "EXPORT .MID", false, A::ExpMidi);
    } else {
        b.button((r.0 + 88.0, r.1, 84.0, r.3), "EXPORT WAV", false, A::ExpClip);
    }

    if let Some(m) = c.as_midi() {
        roll(b, st, ui, c, m, t, s);
    } else if let Some(a) = c.as_audio() {
        wave_view(b, st, a, c, t, s, wave);
    }
    lane_strip(b, st, ui, c);
}

fn roll(b: &mut B, st: &Studio, ui: &Ui, c: &Clip, m: &MidiClip, t: usize, s: usize) {
    let ppb = ROLL_W as f64 / ROLL_SPAN;
    let col = track_rgb(st, t);
    // Ruler.
    let b0 = ui.roll_beat;
    for i in 0..=(ROLL_SPAN as i32) {
        let beat = b0 + i as f64;
        let x = ROLL_X + i as f32 * ppb as f32;
        if beat <= m.len + 1e-9 && i < ROLL_SPAN as i32 {
            b.text((x + 2.0, 58.0, 40.0, 4.0 + 8.0), &format!("{}", beat as i64 + 1), 8.0, ink(0.5), 0);
        }
    }
    for r in 0..ROLL_ROWS {
        let p = ui.top_pitch.saturating_sub(r as u8);
        let y = ROLL_Y + r as f32 * ROLL_ROW_H;
        b.boxed((4.0, y, 40.0, ROLL_ROW_H - 1.0), if is_black(p) { ink(0.12) } else { ink(0.28) }, NONE, &pitch_name(p), 10.0, if is_black(p) { ink(0.85) } else { paper(1.0) }, 1, 3.0);
        b.rect((ROLL_X, y, ROLL_W, ROLL_ROW_H - 1.0), if is_black(p) { ink(0.04) } else { ink(0.08) }, if p == ui.cur_pitch { ink(0.5) } else { NONE }, 0.0);
    }
    let h = ROLL_ROWS as f32 * ROLL_ROW_H;
    for i in 0..(ROLL_SPAN as i32 * 4) {
        let beat = b0 + i as f64 / 4.0;
        let x = ROLL_X + (i as f64 * ppb / 4.0) as f32;
        let on_bar = (beat % st.p.bar()).abs() < 1e-9;
        let on_beat = (beat % 1.0).abs() < 1e-9;
        if on_bar || on_beat || ppb > 60.0 {
            b.rect((x, ROLL_Y, 1.0, h), ink(if on_bar { 0.45 } else if on_beat { 0.22 } else { 0.07 }), NONE, 0.0);
        }
    }
    // Where the clip ends.
    if b0 + ROLL_SPAN > m.len {
        let x = ROLL_X + ((m.len - b0).max(0.0) * ppb) as f32;
        b.rect((x, ROLL_Y, (ROLL_X + ROLL_W - x).max(0.0), h), paper(0.6), NONE, 0.0);
    }
    for n in &m.notes {
        if n.start + n.len < b0 || n.start >= b0 + ROLL_SPAN || n.key > ui.top_pitch || n.key + ROLL_ROWS as u8 <= ui.top_pitch {
            continue;
        }
        let r = (ui.top_pitch - n.key) as f32;
        let x = ROLL_X + ((n.start - b0) * ppb) as f32;
        let w = ((n.len * ppb) as f32 - 1.0).max(4.0);
        let (x, w) = if x < ROLL_X { (ROLL_X, w - (ROLL_X - x)) } else { (x, w) };
        let w = w.min(ROLL_X + ROLL_W - x).max(2.0);
        let sel = ui.sel_note == Some((n.start, n.key));
        b.rect((x, ROLL_Y + r * ROLL_ROW_H + 1.0, w, ROLL_ROW_H - 3.0), rgb(col, 0.45 + n.vel as f32 / 127.0 * 0.55), if sel { ink(1.0) } else { NONE }, 3.0);
    }
    if st.state(t, s) == PLAYING {
        let ph = st.link.phase[t].get() as f64 * m.len;
        if ph >= b0 && ph < b0 + ROLL_SPAN {
            b.rect((ROLL_X + ((ph - b0) * ppb) as f32, ROLL_Y, 2.0, h), acc(1.0), NONE, 0.0);
        }
    }
    // The 16 steps the pads write at the cursor pitch.
    for i in 0..16 {
        let beat = b0 + i as f64 * 0.25;
        let on = m.note_at(beat, ui.cur_pitch).is_some();
        let x = ROLL_X + (i as f64 * ppb / 4.0) as f32;
        b.rect((x + 1.0, ROLL_Y + h + 2.0, (ppb / 4.0) as f32 - 3.0, 6.0), if on { acc(1.0) } else { ink(0.2) }, NONE, 1.0);
    }
    b.hot((ROLL_X, ROLL_Y, ROLL_W, h), A::Roll);
    // Scroll buttons.
    let by = ROLL_Y + h + 10.0;
    b.button((4.0, by, 46.0, 30.0), "UP", false, A::RollPitch(1));
    b.button((52.0, by, 46.0, 30.0), "DOWN", false, A::RollPitch(-1));
    b.button((100.0, by, 46.0, 30.0), "<", false, A::RollBeat(-1));
    b.button((148.0, by, 46.0, 30.0), ">", false, A::RollBeat(1));
    b.button((204.0, by, 84.0, 30.0), "BOUNCE", false, A::Bounce);
    b.text((292.0, by, 312.0, 30.0), "record the instrument into an audio clip", 9.0, ink(0.5), 0);
    let _ = c;
}

fn wave_view(b: &mut B, st: &Studio, a: &AudioClip, _c: &Clip, t: usize, s: usize, wave: &mut WaveCache) {
    let col = track_rgb(st, t);
    b.rect((WAVE_X, WAVE_Y, WAVE_W, WAVE_H), ink(0.05), ink(0.15), 4.0);
    let total = a.data_beats().max(0.25);
    let sx = WAVE_X + (a.start_b / total) as f32 * WAVE_W;
    let ex = WAVE_X + (a.end_b / total) as f32 * WAVE_W;
    b.rect((sx, WAVE_Y, (ex - sx).max(1.0), WAVE_H), rgb(col, 0.12), NONE, 0.0);
    let peaks: Vec<(f32, f32)> = wave.get(a, t, s).to_vec();
    let cw = WAVE_W / COLS as f32;
    let mid = WAVE_Y + WAVE_H / 2.0;
    for (i, (mn, mx)) in peaks.iter().enumerate() {
        let x = WAVE_X + i as f32 * cw;
        let inside = x + cw > sx && x < ex;
        let (top, bot) = (mid - mx.clamp(0.0, 1.0) * WAVE_H * 0.48, mid - mn.clamp(-1.0, 0.0) * WAVE_H * 0.48);
        b.rect((x, top, (cw - 0.5).max(1.0), (bot - top).max(1.0)), rgb(col, if inside { 0.9 } else { 0.25 }), NONE, 0.0);
    }
    b.rect((sx - 1.0, WAVE_Y, 3.0, WAVE_H), acc(1.0), NONE, 0.0);
    b.rect((ex - 2.0, WAVE_Y, 3.0, WAVE_H), acc(1.0), NONE, 0.0);
    // Bar lines of the trimmed region.
    let bar = st.p.bar();
    let mut k = 0.0;
    while a.start_b + k < a.end_b - 1e-9 {
        let x = WAVE_X + ((a.start_b + k) / total) as f32 * WAVE_W;
        b.rect((x, WAVE_Y, 1.0, 10.0), ink(0.6), NONE, 0.0);
        k += bar;
    }
    if st.state(t, s) == PLAYING {
        let x = WAVE_X + ((a.start_b + st.link.phase[t].get() as f64 * a.len_beats()) / total) as f32 * WAVE_W;
        b.rect((x, WAVE_Y, 2.0, WAVE_H), ink(1.0), NONE, 0.0);
    }
    b.hot((WAVE_X, WAVE_Y, WAVE_W, WAVE_H), A::Wave);
    let info = format!("trim {:.2} to {:.2} of {:.2} beats  ·  drag the handles", a.start_b, a.end_b, total);
    b.text((4.0, WAVE_Y + WAVE_H + 4.0, 600.0, 16.0), &info, 11.0, ink(0.7), 0);
}

/// The automation lane under the editor: the recorded line, and the record switch.
fn lane_strip(b: &mut B, st: &Studio, _ui: &Ui, c: &Clip) {
    let y = 298.0;
    let (t, _s) = st.sel;
    let _ = t;
    b.button_rgb((4.0, y, 64.0, 36.0), "AUTO", RED, st.auto_rec, A::AutoRec);
    b.stepper((72.0, y, 150.0, 36.0), &st.auto_param.label(), A::AutoParam(-1), A::AutoParam(1));
    b.hot((288.0, y, 316.0, 36.0), A::AutoCut);
    b.button((226.0, y, 56.0, 36.0), "CLEAR", false, A::AutoClear);
    let area = (288.0, y, 316.0, 36.0);
    b.rect(area, ink(0.05), ink(0.15), 3.0);
    match c.lane(st.auto_param) {
        Some(l) if !l.points.is_empty() => {
            let (lo, hi) = st.auto_param.range();
            let len = c.len_beats().max(0.25);
            let n = 79;
            let mut prev: Option<f32> = None;
            for i in 0..n {
                let beat = len * i as f64 / (n - 1) as f64;
                let v = l.value_at(beat).unwrap_or(lo);
                let f = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
                let h = (f * 30.0).max(1.0);
                let _ = prev.replace(f);
                b.rect((area.0 + 2.0 + i as f32 * 3.95, area.1 + area.3 - 2.0 - h, 3.0, h), acc(0.8), NONE, 0.0);
            }
        }
        _ => b.text(area, if st.auto_rec { "move the control while the clip plays" } else { "no lane. AUTO then move a fader" }, 10.0, ink(0.5), 1),
    }
    if let Some((a, z)) = _ui.cut {
        let len = c.len_beats().max(0.25);
        let (a, z) = (a.min(z), a.max(z));
        let (x0, x1) = (area.0 + 2.0 + (a / len) as f32 * (area.2 - 4.0), area.0 + 2.0 + (z / len) as f32 * (area.2 - 4.0));
        b.rect((x0, area.1, (x1 - x0).max(2.0), area.3), rgb(RED, 0.35), rgb(RED, 0.9), 2.0);
    } else if c.lane(st.auto_param).is_some_and(|l| !l.points.is_empty()) {
        b.text((area.0, area.1 - 11.0, area.2, 10.0), "drag across the lane to cut points", 8.0, ink(0.45), 2);
    }
}

// ------------------------------------------------------------------ mixer

fn meter(b: &mut B, r: R, level: f32) {
    b.rect(r, ink(0.08), NONE, 2.0);
    let h = (level.clamp(0.0, 1.0).sqrt() * r.3).max(0.0);
    let color = if level > 0.95 { RED } else { GREEN };
    b.rect((r.0, r.1 + r.3 - h, r.2, h), rgb(color, 0.9), NONE, 2.0);
}

fn slider_h(b: &mut B, r: R, f: f32, centre: bool, color: Paint, a: A) {
    b.rect(r, ink(0.07), ink(0.2), 4.0);
    if centre {
        let mid = r.0 + r.2 / 2.0;
        let x = r.0 + f.clamp(0.0, 1.0) * r.2;
        b.rect((mid.min(x), r.1 + 3.0, (x - mid).abs().max(2.0), r.3 - 6.0), color, NONE, 2.0);
    } else {
        b.rect((r.0 + 2.0, r.1 + 3.0, ((r.2 - 4.0) * f.clamp(0.0, 1.0)).max(1.0), r.3 - 6.0), color, NONE, 2.0);
    }
    b.hot(r, a);
}

/// The mixer in two pages so that every control is at least 36 px tall: STRIPS (name, ARM, MON, M, S and a tall
/// fader with its meter; the selected track's settings on the right) and SENDS (reverb and delay sends and pan of
/// every strip, with the level and meter beside them; the returns and master on the right). PAGE switches.
fn mixer(b: &mut B, st: &Studio, ui: &Ui) {
    let sends = ui.mix_page == 1;
    for t in 0..TRACKS {
        let x = 4.0 + t as f32 * 76.0;
        let w = 72.0;
        let tr = &st.p.tracks[t];
        let c = track_rgb(st, t);
        let sel = t == st.sel.0;
        b.boxed((x, 38.0, w, 36.0), rgb(c, if sel { 0.6 } else { 0.28 }), if sel { acc(1.0) } else { NONE }, &clip_name_short(&tr.name, 12), if tr.name.chars().count() > 9 { 8.5 } else { 10.0 }, ink(1.0), 1, 4.0);
        b.hot((x, 38.0, w, 36.0), A::Sel(t as u8));
        let lv = &st.link.live[t];
        let (sa, sb) = (lv[2].get(), lv[3].get());
        if sends {
            slider_h(b, (x, 76.0, w, 36.0), sa.max(tr.send_a), false, rgb(0x4FD1C5, 0.8), A::Slide(Tgt::SendA(t as u8), true));
            b.text((x + 4.0, 76.0, w - 8.0, 36.0), "REV", 9.0, ink(0.8), 0);
            slider_h(b, (x, 114.0, w, 36.0), sb.max(tr.send_b), false, rgb(0xA78BFA, 0.8), A::Slide(Tgt::SendB(t as u8), true));
            b.text((x + 4.0, 114.0, w - 8.0, 36.0), "DLY", 9.0, ink(0.8), 0);
            slider_h(b, (x, 152.0, w, 36.0), (tr.pan + 1.0) / 2.0, true, rgb(c, 0.8), A::Slide(Tgt::Pan(t as u8), true));
            b.text((x + 4.0, 152.0, w - 8.0, 36.0), if tr.pan.abs() < 0.03 { "PAN C".to_string() } else { format!("PAN {:+.0}", tr.pan * 100.0) }.as_str(), 9.0, ink(0.9), 0);
            // The level, shown (the fader is on the STRIPS page).
            let f = (tr.vol / 1.25).clamp(0.0, 1.0);
            let fr = (x, 192.0, 56.0, 144.0);
            b.rect(fr, ink(0.07), ink(0.2), 4.0);
            b.rect((fr.0 + 2.0, fr.1 + fr.3 - 2.0 - (fr.3 - 4.0) * f, fr.2 - 4.0, ((fr.3 - 4.0) * f).max(1.0)), rgb(c, 0.55), NONE, 3.0);
            b.text((fr.0, fr.1 + 2.0, fr.2, 14.0), &format!("{:.0}", tr.vol / 1.25 * 100.0), 9.0, ink(0.9), 1);
            meter(b, (x + 59.0, 192.0, 13.0, 144.0), st.link.peak[t].get());
        } else {
            b.button_rgb((x, 76.0, 35.0, 36.0), "ARM", RED, tr.arm, A::Arm(t as u8));
            b.button((x + 37.0, 76.0, 35.0, 36.0), "MON", tr.monitor, A::Mon(t as u8));
            b.button_rgb((x, 114.0, 35.0, 36.0), "M", 0xFFA21F, tr.mute, A::Mute(t as u8));
            b.button_rgb((x + 37.0, 114.0, 35.0, 36.0), "S", 0x5AA9FF, tr.solo, A::Solo(t as u8));
            // Fader and meter.
            let fr = (x, 154.0, 56.0, 182.0);
            b.rect(fr, ink(0.07), ink(0.2), 4.0);
            let f = (tr.vol / 1.25).clamp(0.0, 1.0);
            b.rect((fr.0 + 2.0, fr.1 + fr.3 - 2.0 - (fr.3 - 4.0) * f, fr.2 - 4.0, ((fr.3 - 4.0) * f).max(1.0)), rgb(c, 0.55), NONE, 3.0);
            b.rect((fr.0, fr.1 + fr.3 - 4.0 - (fr.3 - 8.0) * f, fr.2, 4.0), ink(1.0), NONE, 2.0);
            b.text((fr.0, fr.1 + 2.0, fr.2, 14.0), &format!("{:.0}", tr.vol / 1.25 * 100.0), 9.0, ink(0.9), 1);
            b.hot(fr, A::Slide(Tgt::Vol(t as u8), false));
            meter(b, (x + 59.0, 154.0, 13.0, 182.0), st.link.peak[t].get());
        }
        if sel {
            // The control the D-pad (UP / DOWN picks, LEFT / RIGHT changes) is on: level, pan, send A, send B.
            let focus = match (sends, ui.mix_focus) {
                (false, 0) => Some((x, 154.0, 56.0, 182.0)),
                (true, 1) => Some((x, 152.0, w, 36.0)),
                (true, 2) => Some((x, 76.0, w, 36.0)),
                (true, 3) => Some((x, 114.0, w, 36.0)),
                _ => None,
            };
            if let Some(r) = focus {
                b.rect(r, NONE, acc(1.0), 4.0);
            }
        }
        if !st.p.audible(t) {
            b.rect((x, 76.0, w, 260.0), paper(0.35), NONE, 4.0);
        }
    }
    let t = st.sel.0;
    let tr = &st.p.tracks[t];
    let x = 616.0;
    let w = 168.0;
    if sends {
        // Returns and master.
        b.text((x, 38.0, w, 14.0), "RETURNS AND MASTER", 10.0, acc(1.0), 0);
        slider_h(b, (x, 56.0, w, 36.0), st.p.reverb_level, false, rgb(0x4FD1C5, 0.8), A::Slide(Tgt::Rev, true));
        b.text((x + 4.0, 56.0, w - 22.0, 36.0), &format!("REVERB {:.0}", st.p.reverb_level * 100.0), 9.0, ink(0.95), 0);
        slider_h(b, (x, 96.0, w, 36.0), st.p.delay_level, false, rgb(0xA78BFA, 0.8), A::Slide(Tgt::Dly, true));
        b.text((x + 4.0, 96.0, w - 22.0, 36.0), &format!("DELAY {:.0}", st.p.delay_level * 100.0), 9.0, ink(0.95), 0);
        slider_h(b, (x, 136.0, w - 18.0, 36.0), st.p.master / 1.25, false, acc(0.8), A::Slide(Tgt::Master, true));
        b.text((x + 4.0, 136.0, w - 22.0, 36.0), &format!("MASTER {:.0}", st.p.master / 1.25 * 100.0), 10.0, ink(1.0), 0);
        let m = st.link.master_peak[0].get().max(st.link.master_peak[1].get());
        meter(b, (x + w - 14.0, 136.0, 14.0, 36.0), m);
        // The returns' own settings (they were in the project and the engine, but nothing set them).
        b.text((x, 174.0, w, 12.0), "REVERB AND DELAY SETTINGS", 9.0, ink(0.55), 0);
        slider_h(b, (x, 187.0, w, 36.0), st.p.reverb_size, false, rgb(0x4FD1C5, 0.55), A::Slide(Tgt::RevSize, true));
        b.text((x + 4.0, 187.0, w - 8.0, 36.0), &format!("REV SIZE {:.0}", st.p.reverb_size * 100.0), 9.0, ink(0.95), 0);
        slider_h(b, (x, 225.0, w, 36.0), delay_fraction(st.p.delay_beats), false, rgb(0xA78BFA, 0.55), A::Slide(Tgt::DlyTime, true));
        b.text((x + 4.0, 225.0, w - 8.0, 36.0), &format!("DLY TIME {} beat", st.p.delay_beats), 9.0, ink(0.95), 0);
        slider_h(b, (x, 263.0, w, 36.0), st.p.delay_fb / 0.95, false, rgb(0xA78BFA, 0.55), A::Slide(Tgt::DlyFb, true));
        b.text((x + 4.0, 263.0, w - 8.0, 36.0), &format!("DLY FEEDBACK {:.0}", st.p.delay_fb * 100.0), 9.0, ink(0.95), 0);
    } else {
        b.text((x, 38.0, w, 14.0), &format!("TRACK {}  {}", t + 1, if tr.kind == TrackKind::Midi { "NOTES" } else { "AUDIO" }), 11.0, acc(1.0), 0);
        b.button((x, 54.0, 104.0, 36.0), &format!("KIND {}", if tr.kind == TrackKind::Midi { "NOTES" } else { "AUDIO" }), false, A::KindToggle);
        b.button((x + 108.0, 54.0, 60.0, 36.0), "NAME", false, A::Rename);
        let input = if tr.kind == TrackKind::Audio { tr.input.clone().unwrap_or_else(|| "pick source".into()) } else { tr.rec_from.clone().unwrap_or_else(|| "pick source".into()) };
        b.text((x, 92.0, w, 10.0), if tr.kind == TrackKind::Audio { "RECORDS FROM" } else { "RECORDS NOTES FROM" }, 8.0, ink(0.55), 0);
        b.stepper((x, 102.0, w, 36.0), &clip_name_short(&input, 18), A::InputStep(-1), A::InputStep(1));
        if tr.kind == TrackKind::Midi {
            b.text((x, 140.0, w, 10.0), "PLAYS INTO", 8.0, ink(0.55), 0);
            b.stepper((x, 150.0, w, 36.0), &clip_name_short(&st.instrument_label(t), 18), A::InstStep(-1), A::InstStep(1));
        }
        b.stepper((x, 188.0, w, 36.0), &format!("COLOUR {}", tr.color + 1), A::Color(-1), A::Color(1));
        b.stepper((x, 226.0, w, 36.0), &if st.p.rec_bars == 0 { format!("REC FREE ({FREE_BARS} max)") } else { format!("REC {} bars", st.p.rec_bars) }, A::RecBars(-1), A::RecBars(1));
    }
    b.button((x, 300.0, w, 36.0), if sends { "PAGE: SENDS  > STRIPS" } else { "PAGE: STRIPS  > SENDS" }, sends, A::MixPage);
    let _ = ui;
}

// -------------------------------------------------------------- arrangement

fn arrange(b: &mut B, st: &Studio, ui: &Ui) {
    let ppb = ui.arr_ppb;
    let bar = st.p.bar();
    let span = (ARR_W / ppb) as f64;
    let sc = ui.arr_scroll;
    // Ruler.
    let ruler = (ARR_X, 38.0, ARR_W, 36.0);
    b.rect(ruler, ink(0.06), NONE, 3.0);
    b.hot(ruler, A::Ruler);
    let first = (sc / bar).floor() as i64;
    let mut k = first;
    while (k as f64) * bar < sc + span {
        let beat = k as f64 * bar;
        let x = ARR_X + ((beat - sc) as f32) * ppb;
        if x >= ARR_X - 0.5 {
            b.rect((x, 38.0, 1.0, 38.0 + ARR_LANES as f32 * LANE_H), ink(0.14), NONE, 0.0);
            let skip = if ppb < 6.0 { 4 } else if ppb < 10.0 { 2 } else { 1 };
            if k % skip == 0 {
                b.text((x + 2.0, 46.0, 40.0, 14.0), &format!("{}", k + 1), 10.0, ink(0.75), 0);
            }
        }
        k += 1;
    }
    if st.p.loop_on || st.p.loop_b > st.p.loop_a {
        let (a, bb) = (st.p.loop_a, st.p.loop_b);
        let x0 = ARR_X + (((a - sc) as f32) * ppb).max(0.0);
        let x1 = (ARR_X + ((bb - sc) as f32) * ppb).min(ARR_X + ARR_W);
        if x1 > x0 {
            b.rect((x0, 38.0, x1 - x0, 36.0), acc(if st.p.loop_on { 0.45 } else { 0.15 }), NONE, 3.0);
        }
    }
    // Five lanes of 36 px at a time; TRK ^ / TRK v step through the eight tracks.
    for t in ui.arr_top..(ui.arr_top + ARR_LANES).min(TRACKS) {
        let y = ARR_Y + (t - ui.arr_top) as f32 * LANE_H;
        let c = track_rgb(st, t);
        let sel = t == st.sel.0;
        b.boxed((4.0, y, 54.0, LANE_H - 1.0), rgb(c, if sel { 0.6 } else { 0.28 }), if sel { acc(1.0) } else { NONE }, &format!("T{}", t + 1), 10.0, ink(1.0), 1, 3.0);
        b.rect((ARR_X, y, ARR_W, LANE_H - 1.0), ink(0.05), NONE, 2.0);
        for (i, ac) in st.p.tracks[t].arr.iter().enumerate() {
            if ac.start + ac.len < sc || ac.start > sc + span {
                continue;
            }
            let x0 = ARR_X + (((ac.start - sc) as f32) * ppb).max(0.0);
            let x1 = (ARR_X + (((ac.start + ac.len) - sc) as f32) * ppb).min(ARR_X + ARR_W);
            if x1 - x0 < 1.0 {
                continue;
            }
            let selc = ui.arr_sel == Some((t, i));
            b.boxed((x0, y + 1.0, x1 - x0 - 1.0, LANE_H - 3.0), rgb(c, 0.85), if selc { ink(1.0) } else { NONE }, if x1 - x0 > 36.0 { &ac.clip.name } else { "" }, 9.0, paper(1.0), 0, 3.0);
        }
        b.hot((ARR_X, y, ARR_W, LANE_H - 1.0), A::Lane(t as u8));
    }
    // Cursor and playhead.
    let h = ARR_LANES as f32 * LANE_H;
    let cx = ARR_X + ((ui.arr_cursor - sc) as f32) * ppb;
    if cx >= ARR_X && cx < ARR_X + ARR_W {
        b.rect((cx, 38.0, 2.0, 38.0 + h), acc(1.0), NONE, 0.0);
    }
    let snap = st.clock.snap();
    if snap.running {
        let px = ARR_X + ((snap.beat - sc) as f32) * ppb;
        if px >= ARR_X && px < ARR_X + ARR_W {
            b.rect((px, 38.0, 1.0, 38.0 + h), ink(1.0), NONE, 0.0);
        }
    }
    // Controls.
    let y1 = ARR_Y + h + 2.0;
    let mut x = 4.0;
    let mut btn = |b: &mut B, w: f32, label: &str, on: bool, a: A, red: bool| {
        let r = (x, y1, w, 36.0);
        if red {
            b.button_rgb(r, label, RED, on, a);
        } else {
            b.button(r, label, on, a);
        }
        x += w + 3.0;
    };
    btn(b, 52.0, "RECORD", st.arr_rec, A::ArrRec, true);
    btn(b, 56.0, "PLAY ARR", false, A::ArrPlay, false);
    btn(b, 50.0, "LOOP", st.p.loop_on, A::ArrLoop, false);
    btn(b, 40.0, "ZM-", false, A::ArrZoom(-1), false);
    btn(b, 40.0, "ZM+", false, A::ArrZoom(1), false);
    btn(b, 36.0, "<", false, A::ArrScroll(-1), false);
    btn(b, 36.0, ">", false, A::ArrScroll(1), false);
    btn(b, 46.0, "START", false, A::ArrHome, false);
    let y2 = y1 + 38.0;
    let mut x2 = 4.0;
    let mut btn2 = |b: &mut B, w: f32, label: &str, a: A| {
        b.button((x2, y2, w, 36.0), label, false, a);
        x2 += w + 3.0;
    };
    btn2(b, 74.0, "PLACE CLIP", A::ArrIns);
    btn2(b, 50.0, "SPLIT", A::ArrSplit);
    btn2(b, 44.0, "DUP", A::ArrDup);
    btn2(b, 44.0, "DEL", A::ArrDel);
    btn2(b, 54.0, "BAR <", A::ArrNudge(-1));
    btn2(b, 54.0, "BAR >", A::ArrNudge(1));
    btn2(b, 52.0, "TRK ^", A::ArrTrack(-1));
    btn2(b, 52.0, "TRK v", A::ArrTrack(1));
    let _ = (&mut btn, &mut btn2);
    let info = match ui.arr_sel.and_then(|(t, i)| st.p.tracks[t].arr.get(i).map(|c| (t, c))) {
        Some((t, c)) => format!("T{} {}  bar {:.1}, {:.1} bars", t + 1, c.clip.name, c.start / bar + 1.0, c.len / bar),
        None => format!("cursor bar {:.2}   song {:.1} bars", ui.arr_cursor / bar + 1.0, st.p.song_beats() / bar),
    };
    b.text((470.0, y2, 312.0, 36.0), &info, 11.0, ink(0.8), 2);
}

// ------------------------------------------------------------------- file

fn file(b: &mut B, st: &Studio, ui: &Ui) {
    b.text((4.0, 38.0, 400.0, 18.0), "SAVED PROJECTS", 11.0, acc(1.0), 0);
    for i in 0..7 {
        let idx = ui.file_top + i;
        let y = 58.0 + i as f32 * 38.0;
        let r = (4.0, y, 330.0, 36.0);
        match ui.projects.get(idx) {
            Some(n) => {
                let sel = idx == ui.file_sel;
                b.boxed(r, if sel { acc(1.0) } else { ink(0.07) }, ink(0.2), n, 12.0, if sel { paper(1.0) } else { ink(1.0) }, 0, 4.0);
                b.hot(r, A::FileRow(i as u8));
            }
            None => b.rect(r, ink(0.03), NONE, 4.0),
        }
    }
    if ui.projects.is_empty() {
        b.text((12.0, 66.0, 320.0, 30.0), "Nothing saved yet. SAVE AS NEW makes the first one.", 11.0, ink(0.7), 0);
    }
    b.button((338.0, 58.0, 54.0, 36.0), "UP", false, A::FileScroll(-1));
    b.button((338.0, 96.0, 54.0, 36.0), "DOWN", false, A::FileScroll(1));
    let x = 404.0;
    let w = 184.0;
    let mut y = 38.0;
    let mut two = |b: &mut B, l: (&str, A), r: (&str, A), y: &mut f32| {
        b.button((x, *y, w, 36.0), l.0, false, l.1);
        b.button((x + w + 8.0, *y, w, 36.0), r.0, false, r.1);
        *y += 40.0;
    };
    two(b, ("SAVE", A::FileSave), ("SAVE AS NEW", A::FileSaveNew), &mut y);
    two(b, ("LOAD SELECTED", A::FileLoad), ("NEW PROJECT", A::FileNew), &mut y);
    two(b, ("EXPORT MIXDOWN", A::ExpMix), ("EXPORT STEMS", A::ExpStems), &mut y);
    two(b, ("CLIP AS WAV", A::ExpClip), ("CLIP AS .MID", A::ExpMidi), &mut y);
    let running = st.export.is_some() || !ui.stems.is_empty();
    let info = format!(
        "PROJECT  {}{}\nFOLDER   {}\nAUTOSAVE every 30 s while edited\nRESTORE  load the (autosave) row after a crash\nEXPORTS  24-bit stereo WAV, 48 kHz, in the project's exports folder\nMIXDOWN renders the arrangement (record or place clips first)\nNOTE tracks: BOUNCE them to audio (CLIP view) or export .mid{}",
        st.p.name,
        if st.dirty { " (unsaved)" } else { "" },
        st.dir.as_ref().and_then(|d| d.file_name()).map(|d| d.to_string_lossy().into_owned()).unwrap_or_else(|| "not saved yet".into()),
        if running { "\nEXPORTING ..." } else { "" }
    );
    b.text((x, y + 4.0, w * 2.0 + 8.0, 150.0), &info, 10.0, ink(0.75), 0);
}
