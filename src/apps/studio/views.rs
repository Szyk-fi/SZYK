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
    b.text((4.0, 340.0, 516.0, 18.0), &st.status, 11.0, ink(0.75), 0);
    b.text((520.0, 338.0, 262.0, 20.0), &right, 13.0, acc(1.0), 2);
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
            // A clip with an instrument of its own says which (it overrides its track's).
            if let Some(d) = st.p.clip(t, s).and_then(|c| c.device.as_deref()) {
                let on = matches!(state, PLAYING | STOP_QUEUED);
                b.text((x + 3.0, y + 22.0, 70.0, 10.0), &format!("> {}", clip_name_short(d, 10)), 7.5, if on { paper(0.9) } else { acc(1.0) }, 0);
            }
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
    // The clip's instrument: its own, else its track's. DEV- / DEV+ step through them (the first stop follows the track).
    b.button((x, 266.0, 54.0, 36.0), "DEV-", false, A::DevStep(-1));
    b.button((x + 56.0, 266.0, 56.0, 36.0), "DEV+", false, A::DevStep(1));
    let info = match st.p.clip(ct, cs) {
        Some(c) if c.is_midi() => format!("T{} S{} notes{}\n{}\n> {}", ct + 1, cs + 1, if c.looping { " loop" } else { " 1-shot" }, clip_name_short(&c.name, 18), clip_name_short(&st.clip_device_label(ct, cs), 18)),
        Some(c) => format!("T{} S{} audio{}\n{}", ct + 1, cs + 1, if c.looping { " loop" } else { " 1-shot" }, clip_name_short(&c.name, 18)),
        None => format!("T{} S{}\nempty\n{}", ct + 1, cs + 1, if tr.arm { "armed: tap to record" } else { "arm in MIXER" }),
    };
    b.text((x, 304.0, 112.0, 36.0), &info, 9.0, ink(0.8), 0);
    // First run: an empty project says what to do (GOT IT hides it; any clip hides it for good).
    if !ui.hello_off && !st.p.tracks.iter().any(|t| t.has_clips()) {
        let c = (84.0, 118.0, 440.0, 176.0);
        b.boxed(c, paper(1.0), acc(1.0), "", 10.0, ink(1.0), 1, 8.0);
        b.text((c.0 + 14.0, c.1 + 8.0, 410.0, 22.0), "WELCOME TO STUDIO", 15.0, acc(1.0), 0);
        b.text((c.0 + 14.0, c.1 + 34.0, 412.0, 82.0), "1  Tap a slot, then NEW CLIP: notes you draw or play.\n2  Or arm an audio track on MIXER and tap a slot to record any app.\n3  Press PLAY, tap tempo on the number, MET for a click.\n4  Launch scenes, then RECORD them into ARRANGE. FILE saves and exports.", 11.0, ink(0.9), 0);
        b.button((c.0 + 14.0, c.1 + 124.0, 124.0, 40.0), "NEW CLIP", false, A::NewClip);
        b.button((c.0 + 146.0, c.1 + 124.0, 150.0, 40.0), "TEMPLATES", false, A::Tab(View::File));
        b.button((c.0 + 304.0, c.1 + 124.0, 122.0, 40.0), "GOT IT", false, A::Hello);
    }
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
    let page = ui.clip_page(c.is_midi());
    header(b, st, c, t, s, page);
    match page {
        ClipPage::Edit => {
            edit_panel(b, st, ui, c, t, s);
            if let Some(m) = c.as_midi() {
                roll(b, st, ui, m, t, s);
                vel_lane(b, st, ui, m, t);
                roll_buttons(b, st, c);
            } else if let Some(a) = c.as_audio() {
                wave_view(b, st, a, t, s, wave);
            }
        }
        ClipPage::Device => {
            device_panel(b, st, c, t, s);
            device_page(b, st, ui, c, t, s);
        }
        ClipPage::Auto => {
            auto_panel(b, st, ui, c, t, s);
            auto_page(b, st, ui, c, t, s);
        }
    }
}

/// The Bitwig-style header: the picture and name of the instrument the clip plays into, what the clip is, and
/// the pages.
fn header(b: &mut B, st: &Studio, c: &Clip, t: usize, s: usize, page: ClipPage) {
    let midi = c.is_midi();
    let (dev, own) = st.clip_device(t, s);
    let r = (4.0, 38.0, 36.0, 36.0);
    let name = if midi { dev.clone() } else { None };
    match name.as_deref().and_then(|n| super::device::picture_id(st, n)) {
        Some(id) => b.cells.push(crate::app::DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill: Paint { k: 5, rgb: id, a: 1.0 }, line: ink(0.3), radius: 6.0, ..Default::default() }),
        None => {
            let initial = name.as_deref().and_then(|n| n.chars().next()).map(|ch| ch.to_uppercase().to_string()).unwrap_or_else(|| if midi { "-".into() } else { "~".into() });
            b.boxed(r, rgb(track_rgb(st, t), 0.35), ink(0.3), &initial, 16.0, ink(1.0), 1, 6.0);
        }
    }
    if midi {
        b.hot(r, A::ClipPage(ClipPage::Device));
    }
    let title = if midi {
        match &dev {
            Some(d) => format!("{}  {}", clip_name_short(&d.to_uppercase(), 18), if own { "(THIS CLIP)" } else { "(TRACK)" }),
            None => "NO INSTRUMENT".to_string(),
        }
    } else {
        "AUDIO CLIP".to_string()
    };
    b.text((44.0, 38.0, 286.0, 20.0), &title, 13.0, acc(1.0), 0);
    let sub = format!("T{} S{}  {}  {:.1} bars", t + 1, s + 1, clip_name_short(&c.name, 14), c.len_beats() / st.p.bar());
    b.text((44.0, 58.0, 286.0, 16.0), &sub, 10.0, ink(0.7), 0);
    let tabs: &[(&str, ClipPage)] = if midi { &[("EDIT", ClipPage::Edit), ("DEVICE", ClipPage::Device), ("AUTO", ClipPage::Auto)] } else { &[("EDIT", ClipPage::Edit), ("AUTO", ClipPage::Auto)] };
    for (i, (l, p)) in tabs.iter().enumerate() {
        b.button((336.0 + i as f32 * 90.0, 38.0, 86.0, 36.0), l, page == *p, A::ClipPage(*p));
    }
}

/// Two half-width buttons on one row of the right-hand panel.
fn pair(b: &mut B, r: R, l: (&str, bool, A), rt: (&str, bool, A)) {
    b.button((r.0, r.1, 84.0, r.3), l.0, l.1, l.2);
    b.button((r.0 + 88.0, r.1, 84.0, r.3), rt.0, rt.1, rt.2);
}

const PX: f32 = 612.0;
const PW: f32 = 172.0;
fn prow(i: usize) -> R {
    (PX, 38.0 + 38.0 * i as f32, PW, 36.0)
}

fn edit_panel(b: &mut B, st: &Studio, ui: &Ui, c: &Clip, t: usize, s: usize) {
    let bar = st.p.bar();
    let playing = matches!(st.state(t, s), PLAYING | RECORDING);
    let ql = c.quant.map(|q| q.label()).unwrap_or("GLOBAL");
    b.stepper(prow(0), &format!("LEN {} bars", (c.len_beats() / bar).round() as i32), A::ClipLen(-1), A::ClipLen(1));
    if c.is_midi() {
        let nl = NOTE_LENS.iter().position(|v| *v == ui.note_len).unwrap_or(0);
        let nlab = ["1/16", "1/8", "1/4", "1/2", "1 bar"][nl];
        b.stepper(prow(1), &format!("NOTE {nlab}"), A::NoteLen(-1), A::NoteLen(1));
        b.stepper(prow(2), &format!("VEL {}", ui.vel), A::Vel(-1), A::Vel(1));
        pair(b, prow(3), ("QUANTIZE", false, A::Quantize), ("DOUBLE", false, A::Double));
        let r = prow(4);
        for (i, (l, a)) in [("-12", A::Transpose(-12)), ("-1", A::Transpose(-1)), ("+1", A::Transpose(1)), ("+12", A::Transpose(12))].into_iter().enumerate() {
            b.button((r.0 + i as f32 * 44.0, r.1, 40.0, r.3), l, false, a);
        }
        pair(b, prow(5), ("HALVE", false, A::Halve), ("CLR NOTES", false, A::ClearNotes));
        pair(b, prow(6), ("LOOP", c.looping, A::Looping), (ql, false, A::ClipQ(1)));
        pair(b, prow(7), (if playing { "STOP" } else { "LAUNCH" }, playing, A::ClipGo), ("DUP", false, A::ClipDup));
    } else if let Some(a) = c.as_audio() {
        let db = 20.0 * a.gain.max(1e-4).log10();
        b.stepper(prow(1), &format!("GAIN {db:+.0} dB"), A::Gain(-1), A::Gain(1));
        pair(b, prow(2), ("REVERSE", a.reverse, A::Reverse), ("WARP", a.warp, A::Warp));
        let r = prow(3);
        for (i, (l, act)) in [("S-", A::Trim(0)), ("S+", A::Trim(1)), ("E-", A::Trim(2)), ("E+", A::Trim(3))].into_iter().enumerate() {
            b.button((r.0 + i as f32 * 44.0, r.1, 40.0, r.3), l, false, act);
        }
        let note = if a.warp { format!("warp: at {:.0} (rec {:.0}) BPM, pitch follows", st.p.bpm, a.src_bpm) } else { "native speed".to_string() };
        b.text(prow(4), &note, 9.0, ink(0.6), 1);
        pair(b, prow(5), ("LOOP", c.looping, A::Looping), (ql, false, A::ClipQ(1)));
        pair(b, prow(6), (if playing { "STOP" } else { "LAUNCH" }, playing, A::ClipGo), ("DUP", false, A::ClipDup));
        pair(b, prow(7), ("DELETE", false, A::ClipDel), ("EXPORT WAV", false, A::ExpClip));
    }
}

fn roll(b: &mut B, st: &Studio, ui: &Ui, m: &MidiClip, t: usize, s: usize) {
    let ppb = ROLL_W as f64 / ROLL_SPAN;
    let col = track_rgb(st, t);
    // Ruler.
    let b0 = ui.roll_beat;
    for i in 0..(ROLL_SPAN as i32) {
        let beat = b0 + i as f64;
        let x = ROLL_X + i as f32 * ppb as f32;
        if beat <= m.len + 1e-9 {
            b.text((x + 2.0, 76.0, 40.0, 10.0), &format!("{}", beat as i64 + 1), 8.0, ink(0.5), 0);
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
    // Punch: the part of the clip an overdub keeps, a red band on the ruler (bright while punch is on).
    {
        let (pa, pb) = (st.p.punch_in.max(b0), st.p.punch_out.min(b0 + ROLL_SPAN));
        if pb > pa {
            b.rect((ROLL_X + ((pa - b0) * ppb) as f32, ROLL_Y - 3.0, ((pb - pa) * ppb) as f32, 3.0), rgb(RED, if st.p.punch_on { 1.0 } else { 0.3 }), NONE, 0.0);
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
}

/// The velocity of every note in view as a bar under the roll: drag a bar to set it.
fn vel_lane(b: &mut B, st: &Studio, ui: &Ui, m: &MidiClip, t: usize) {
    let r = lanes::VEL_R;
    let col = track_rgb(st, t);
    b.rect(r, ink(0.05), ink(0.15), 3.0);
    b.text((4.0, r.1, 40.0, r.3), "VEL", 10.0, ink(0.6), 1);
    let ppb = r.2 as f64 / ROLL_SPAN;
    let b0 = ui.roll_beat;
    let mut any = false;
    for n in m.notes.iter().filter(|n| n.start >= b0 - 1e-9 && n.start < b0 + ROLL_SPAN) {
        any = true;
        let x = r.0 + ((n.start - b0) * ppb) as f32;
        let h = (n.vel as f32 / 127.0 * (r.3 - 6.0)).max(2.0);
        let sel = ui.sel_note == Some((n.start, n.key));
        b.rect((x - 3.0, r.1 + r.3 - 3.0 - h, 6.0, h), rgb(col, if sel { 1.0 } else { 0.7 }), if sel { ink(1.0) } else { NONE }, 2.0);
    }
    if !any {
        b.text(r, "velocity bars appear under the notes", 9.0, ink(0.4), 1);
    }
    b.hot(r, A::VelLane);
}

fn roll_buttons(b: &mut B, st: &Studio, c: &Clip) {
    let by = 302.0;
    b.button((4.0, by, 46.0, 36.0), "UP", false, A::RollPitch(1));
    b.button((52.0, by, 46.0, 36.0), "DOWN", false, A::RollPitch(-1));
    b.button((100.0, by, 46.0, 36.0), "<", false, A::RollBeat(-1));
    b.button((148.0, by, 46.0, 36.0), ">", false, A::RollBeat(1));
    b.button((198.0, by, 84.0, 36.0), "BOUNCE", false, A::Bounce);
    b.button((286.0, by, 76.0, 36.0), "DELETE", false, A::ClipDel);
    b.button((366.0, by, 104.0, 36.0), "EXPORT .MID", false, A::ExpMidi);
    b.button_rgb((474.0, by, 62.0, 36.0), "PUNCH", RED, st.p.punch_on, A::Punch);
    b.text((538.0, by, 70.0, 36.0), &format!("in {:.0}\nout {:.0}", st.p.punch_in, st.p.punch_out), 9.0, ink(0.6), 0);
    let _ = c;
}

fn wave_view(b: &mut B, st: &Studio, a: &AudioClip, t: usize, s: usize, wave: &mut WaveCache) {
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
    // Punch window on the waveform (beats from the clip's start, so from the trim start).
    if let Some((pa, pb)) = st.p.punch_window().or(Some((st.p.punch_in, st.p.punch_out))).filter(|w| w.1 > w.0) {
        let (x0, x1) = (WAVE_X + ((a.start_b + pa) / total) as f32 * WAVE_W, WAVE_X + ((a.start_b + pb).min(a.end_b) / total) as f32 * WAVE_W);
        if x1 > x0 {
            b.rect((x0, WAVE_Y, x1 - x0, WAVE_H), rgb(RED, if st.p.punch_on { 0.22 } else { 0.07 }), NONE, 0.0);
            b.rect((x0, WAVE_Y, 2.0, WAVE_H), rgb(RED, if st.p.punch_on { 0.95 } else { 0.35 }), NONE, 0.0);
            b.rect((x1 - 2.0, WAVE_Y, 2.0, WAVE_H), rgb(RED, if st.p.punch_on { 0.95 } else { 0.35 }), NONE, 0.0);
        }
    }
    b.hot((WAVE_X, WAVE_Y, WAVE_W, WAVE_H), A::Wave);
    let info = format!("trim {:.2} to {:.2} of {:.2} beats - drag the handles", a.start_b, a.end_b, total);
    b.text((4.0, WAVE_Y + WAVE_H + 2.0, 600.0, 14.0), &info, 10.0, ink(0.7), 0);
    // The punch strip: an overdub keeps only IN..OUT (beats from the clip start).
    let y = WAVE_Y + WAVE_H + 16.0;
    b.button_rgb((4.0, y, 70.0, 36.0), "PUNCH", RED, st.p.punch_on, A::Punch);
    b.stepper((78.0, y, 130.0, 36.0), &format!("IN {:.0}", st.p.punch_in), A::PunchIn(-1), A::PunchIn(1));
    b.stepper((212.0, y, 130.0, 36.0), &format!("OUT {:.0}", st.p.punch_out), A::PunchOut(-1), A::PunchOut(1));
    b.text((348.0, y, 256.0, 36.0), if st.p.punch_on { "OVR keeps only IN to OUT" } else { "punch off: OVR keeps the whole pass" }, 9.0, ink(0.6), 0);
}

// ----------------------------------------------------------------- device

fn device_panel(b: &mut B, st: &Studio, c: &Clip, t: usize, s: usize) {
    let playing = matches!(st.state(t, s), PLAYING | RECORDING);
    b.button_rgb(prow(0), "AUTO REC", RED, st.auto_rec, A::AutoRec);
    pair(b, prow(1), ("DIALS UP", false, A::DevTop(-1)), ("DIALS DOWN", false, A::DevTop(1)));
    pair(b, prow(2), (if playing { "STOP" } else { "LAUNCH" }, playing, A::ClipGo), ("DUP", false, A::ClipDup));
    pair(b, prow(3), ("UNDO", false, A::Undo), ("REDO", false, A::Redo));
    let lanes_n = c.auto.iter().filter(|l| l.param == AutoParam::Dev).count();
    let help = format!("Drag a dial to hear it move.\nAUTO REC, then move one while the clip plays: its moves become a lane ({lanes_n} dial lanes here).\nLANE edits the points.");
    b.text((PX, 38.0 + 38.0 * 4.0, PW, 150.0), &help, 9.0, ink(0.6), 0);
}

fn device_page(b: &mut B, st: &Studio, ui: &Ui, c: &Clip, t: usize, s: usize) {
    let (_, own) = st.clip_device(t, s);
    b.text((4.0, 80.0, 70.0, 36.0), "PLAYS INTO", 9.0, ink(0.6), 0);
    b.stepper((76.0, 80.0, 330.0, 36.0), &st.clip_device_label(t, s), A::DevStep(-1), A::DevStep(1));
    b.button((412.0, 80.0, 130.0, 36.0), "FOLLOW TRACK", !own, A::DevFollow);
    let rows = st.dev_rows(t, s);
    if rows.is_empty() {
        let msg = if st.clip_device(t, s).0.is_none() { "No instrument. Step PLAYS INTO with + / - to give this clip one, or pick the track's in the MIXER." } else { "This instrument has published no dials yet." };
        b.text((4.0, 126.0, 600.0, 40.0), msg, 12.0, ink(0.7), 0);
        return;
    }
    let col = track_rgb(st, t);
    for k in 0..device_page::DEV_ROWS {
        let n = ui.dev_top + k;
        let Some(r) = rows.get(n) else { break };
        let y = device_page::DEV_Y + k as f32 * 38.0;
        let sel = n == ui.dev_sel;
        b.boxed((4.0, y, 166.0, 36.0), if sel { ink(0.16) } else { ink(0.06) }, if sel { acc(1.0) } else { ink(0.2) }, &clip_name_short(r.label.trim(), 20), 10.0, ink(0.95), 0, 4.0);
        b.hot((4.0, y, 166.0, 36.0), A::DevSel(n as u8));
        match r.frac() {
            Some(f) => slider_h(b, (174.0, y, 292.0, 36.0), f, false, rgb(col, 0.8), A::Slide(Tgt::Dial(n as u8), true)),
            None => b.boxed((174.0, y, 292.0, 36.0), ink(0.04), ink(0.12), "read-only", 10.0, ink(0.4), 1, 4.0),
        }
        b.text((470.0, y, 92.0, 36.0), &clip_name_short(r.value.trim(), 12), 10.0, ink(0.95), 0);
        let has = r.frac().is_some() && c.lane_id(&LaneId::device(r.label.trim())).is_some_and(|l| !l.points.is_empty());
        if r.frac().is_some() {
            b.button((566.0, y, 42.0, 36.0), "LANE", has, A::DialLane(n as u8));
        }
    }
    let end = (ui.dev_top + device_page::DEV_ROWS).min(rows.len());
    b.text((4.0, 312.0, 560.0, 16.0), &format!("dials {}-{} of {}", ui.dev_top + 1, end, rows.len()), 10.0, ink(0.5), 0);
}

// ------------------------------------------------------------------- auto

fn auto_panel(b: &mut B, st: &Studio, ui: &Ui, c: &Clip, t: usize, s: usize) {
    let id = &st.auto_id;
    let lane = c.lane_id(id);
    let sel = ui.lane_ed.sel.filter(|i| lane.is_some_and(|l| *i < l.points.len()));
    let readout = match (lane, sel) {
        (Some(l), Some(i)) => format!("POINT {} OF {}\nbeat {:.2}\nvalue {}\nthen {}", i + 1, l.points.len(), l.points[i].0, lanes::fmt_val(id, l.points[i].1), l.curve_at(i).label()),
        (Some(l), None) => format!("{}\n{} points\nno point selected\ndrag one to select it", id.label(), l.points.len()),
        _ => format!("{}\nno points yet\ntap the editor", id.label()),
    };
    b.boxed((PX, 38.0, PW, 74.0), ink(0.05), ink(0.15), &readout, 10.0, ink(0.9), 0, 4.0);
    pair(b, prow(2), ("UNDO", false, A::Undo), ("REDO", false, A::Redo));
    let playing = matches!(st.state(t, s), PLAYING | RECORDING);
    let _ = playing;
    let help = "Tap an empty place: add a point.\nDrag a point: move it.\nTap a point: delete it.\nA preset tapped twice doubles its cycles.\nPADS and the D-PAD do the same.";
    b.text((PX, 38.0 + 38.0 * 3.0, PW, 150.0), help, 9.0, ink(0.6), 0);
}

fn auto_page(b: &mut B, st: &Studio, ui: &Ui, c: &Clip, t: usize, s: usize) {
    let id = &st.auto_id;
    let ed = &ui.lane_ed;
    let playing = matches!(st.state(t, s), PLAYING | RECORDING);
    b.button_rgb((4.0, 80.0, 64.0, 36.0), "REC", RED, st.auto_rec, A::AutoRec);
    let live = st.lane_is_live(t, s, id);
    b.stepper((72.0, 80.0, 236.0, 36.0), &format!("{}{}", id.label(), if live { "" } else { " (silent)" }), A::AutoParam(-1), A::AutoParam(1));
    b.button((312.0, 80.0, 60.0, 36.0), "CLEAR", false, A::AutoClear);
    b.button((376.0, 80.0, 100.0, 36.0), &format!("SNAP {}", lanes::SNAPS[ed.snap as usize % lanes::SNAPS.len()].0), false, A::LaneSnap(1));
    b.button((480.0, 80.0, 124.0, 36.0), if playing { "STOP" } else { "LAUNCH" }, playing, A::ClipGo);

    let Some(g) = lanes::geo(st, ed) else { return };
    let r = g.r;
    b.rect(r, ink(0.05), if st.auto_rec { rgb(RED, 0.9) } else { ink(0.18) }, 4.0);
    // Value axis.
    b.text((0.0, r.1 + 2.0, 32.0, 12.0), &lanes::fmt_val(id, g.hi), 8.0, ink(0.5), 2);
    b.text((0.0, r.1 + r.3 - 14.0, 32.0, 12.0), &lanes::fmt_val(id, g.lo), 8.0, ink(0.5), 2);
    for f in [0.25f32, 0.5, 0.75] {
        let v = g.lo + (g.hi - g.lo) * f;
        b.rect((r.0, g.y(v), r.2, 1.0), ink(if (f - 0.5).abs() < 0.01 { 0.14 } else { 0.07 }), NONE, 0.0);
    }
    // Time grid: bars, beats, and the snap step when there is room.
    let bar = st.p.bar();
    let step = lanes::snap_step(st, ed);
    let ppb = r.2 as f64 / g.span;
    let mut k = (g.b0 * 4.0).ceil() / 4.0;
    while k <= g.b0 + g.span + 1e-9 {
        let on_bar = (k % bar).abs() < 1e-9;
        let on_beat = (k % 1.0).abs() < 1e-9;
        let on_step = step.is_some_and(|s| ((k / s).round() * s - k).abs() < 1e-9) && ppb * step.unwrap_or(1.0) >= 12.0;
        if on_bar || on_beat || on_step {
            b.rect((g.x(k), r.1, 1.0, r.3), ink(if on_bar { 0.35 } else if on_beat { 0.18 } else { 0.07 }), NONE, 0.0);
        }
        k += 0.25;
    }
    // The line.
    let lane = c.lane_id(id);
    match lane.filter(|l| !l.points.is_empty()) {
        Some(l) => {
            let colw = 4.0f32;
            let n = (r.2 / colw) as usize;
            let mut prev: Option<f32> = None;
            for i in 0..n {
                let beat = g.b0 + g.span * (i as f64 + 0.5) / n as f64;
                let v = l.value_at(beat).unwrap_or(g.lo);
                let y = g.y(v);
                let (y0, y1) = match prev {
                    Some(p) => (p.min(y), p.max(y)),
                    None => (y, y),
                };
                b.rect((r.0 + i as f32 * colw, y0 - 1.0, colw, (y1 - y0) + 2.5), acc(if live { 0.9 } else { 0.35 }), NONE, 0.0);
                prev = Some(y);
            }
            for (i, p) in l.points.iter().enumerate() {
                if p.0 < g.b0 - 1e-9 || p.0 > g.b0 + g.span + 1e-9 {
                    continue;
                }
                let is_sel = ed.sel == Some(i);
                let sz = if is_sel { 14.0 } else { 10.0 };
                b.rect((g.x(p.0) - sz / 2.0, g.y(p.1) - sz / 2.0, sz, sz), if is_sel { paper(1.0) } else { ink(0.95) }, if is_sel { acc(1.0) } else { ink(0.4) }, sz / 2.0);
            }
            if let Some(i) = ed.sel.filter(|i| *i < l.points.len()) {
                let p = l.points[i];
                let label = format!("{:.2}  {}", p.0, lanes::fmt_val(id, p.1));
                let lx = (g.x(p.0) - 40.0).clamp(r.0 + 2.0, r.0 + r.2 - 82.0);
                let ly = if g.y(p.1) - r.1 > 30.0 { g.y(p.1) - 30.0 } else { g.y(p.1) + 12.0 };
                b.boxed((lx, ly, 80.0, 16.0), paper(0.92), acc(1.0), &label, 10.0, ink(1.0), 1, 3.0);
            }
        }
        None => {
            let msg = if st.auto_rec { "recording: move a dial, the stick or a hand while the clip plays" } else { "tap to add a point, drag to move it, tap a point to delete it" };
            b.text(r, msg, 11.0, ink(0.45), 1);
        }
    }
    if !live {
        b.text((r.0 + 4.0, r.1 + 2.0, r.2 - 8.0, 14.0), "this clip's instrument has no dial of this name now: the lane is kept, but silent", 9.0, rgb(RED, 0.9), 0);
    }
    // The cursor and the playhead.
    if ed.cursor >= g.b0 && ed.cursor <= g.b0 + g.span {
        b.rect((g.x(ed.cursor), r.1, 1.0, r.3), acc(0.5), NONE, 0.0);
    }
    if st.state(t, s) == PLAYING {
        let ph = st.link.phase[t].get() as f64 * g.len;
        if ph >= g.b0 && ph <= g.b0 + g.span {
            b.rect((g.x(ph), r.1, 2.0, r.3), ink(1.0), NONE, 0.0);
        }
    }
    b.hot(r, A::LaneCanvas);

    // Presets (a second tap on the same one doubles its cycles).
    for (i, p) in Preset::ALL.iter().enumerate() {
        let mut l = p.label().to_string();
        if ed.preset == Some(i as u8) && ed.cycles > 0 {
            l = format!("{l} x{}", lanes::CYCLES[ed.cycles as usize % lanes::CYCLES.len()]);
        }
        b.button((4.0 + i as f32 * 100.0, 264.0, 96.0, 36.0), &l, ed.preset == Some(i as u8), A::LanePreset(i as u8));
    }
    // Zoom, scroll, add, shape, delete.
    let (zi, _) = ed.zoom_of(id);
    b.stepper((4.0, 302.0, 150.0, 36.0), &format!("ZOOM {}x", lanes::ZOOMS[zi as usize % lanes::ZOOMS.len()]), A::LaneZoom(-1), A::LaneZoom(1));
    b.button((158.0, 302.0, 46.0, 36.0), "<", false, A::LaneScroll(-1));
    b.button((208.0, 302.0, 46.0, 36.0), ">", false, A::LaneScroll(1));
    b.button((260.0, 302.0, 90.0, 36.0), "ADD PT", false, A::LaneAdd);
    let sel_curve = lane.and_then(|l| ed.sel.filter(|i| *i < l.points.len()).map(|i| l.curve_at(i).label()));
    b.button((354.0, 302.0, 128.0, 36.0), &format!("SHAPE {}", sel_curve.unwrap_or("ALL")), false, A::LaneCurve);
    b.button((486.0, 302.0, 118.0, 36.0), "DELETE PT", false, A::LaneDel);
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
    if !sends {
        b.stepper((x, 264.0, w, 36.0), &if st.p.swing <= 50 { "SWING off".to_string() } else { format!("SWING {}%", st.p.swing) }, A::Swing(-1), A::Swing(1));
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
            let room = (ARR_X + ARR_W - x - 2.0).min(40.0);
            if k % skip == 0 && room >= 16.0 {
                b.text((x + 2.0, 46.0, room, 14.0), &format!("{}", k + 1), 10.0, ink(0.75), 0);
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
    let mut previews = 0usize;
    // Five lanes of 36 px at a time; TRK ^ / TRK v step through the eight tracks.
    for t in ui.arr_top..(ui.arr_top + ARR_LANES).min(TRACKS) {
        let y = ARR_Y + (t - ui.arr_top) as f32 * LANE_H;
        let c = track_rgb(st, t);
        let sel = t == st.sel.0;
        b.boxed((4.0, y, 22.0, LANE_H - 1.0), rgb(c, if sel { 0.6 } else { 0.28 }), if sel { acc(1.0) } else { NONE }, &format!("{}", t + 1), 10.0, ink(1.0), 1, 3.0);
        // Mute and solo for this lane (the same switches as the mixer's), each a full-height touch target.
        b.button_rgb((28.0, y, 33.0, LANE_H - 1.0), "M", 0xFFA21F, st.p.tracks[t].mute, A::Mute(t as u8));
        b.button_rgb((63.0, y, 33.0, LANE_H - 1.0), "S", 0x5AA9FF, st.p.tracks[t].solo, A::Solo(t as u8));
        // Per-track level, live (the same peak the mixer shows).
        meter(b, (97.0, y, 6.0, LANE_H - 1.0), st.link.peak[t].get());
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
            b.boxed((x0, y + 1.0, x1 - x0 - 1.0, LANE_H - 3.0), rgb(c, 0.85), if selc { ink(1.0) } else { NONE }, if x1 - x0 > 52.0 { &ac.clip.name } else { "" }, 9.0, paper(1.0), 0, 3.0);
            let label_w = if x1 - x0 > 52.0 { ac.clip.name.chars().count() as f32 * 5.8 + 8.0 } else { 0.0 };
            arr_preview(b, ac, (x0, y + 1.0, x1 - x0 - 1.0, LANE_H - 3.0), sc, ppb, label_w, &mut previews);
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
    btn(b, 100.0, "BOUNCE SCENE", false, A::BounceScene, false);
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
    let two = |b: &mut B, l: (&str, A), r: (&str, A), y: &mut f32| {
        b.button((x, *y, w, 36.0), l.0, false, l.1);
        b.button((x + w + 8.0, *y, w, 36.0), r.0, false, r.1);
        *y += 40.0;
    };
    two(b, ("SAVE", A::FileSave), ("SAVE AS NEW", A::FileSaveNew), &mut y);
    two(b, ("LOAD SELECTED", A::FileLoad), ("NEW PROJECT", A::FileNew), &mut y);
    two(b, ("EXPORT MIXDOWN", A::ExpMix), ("EXPORT STEMS", A::ExpStems), &mut y);
    two(b, ("CLIP AS WAV", A::ExpClip), ("CLIP AS .MID", A::ExpMidi), &mut y);
    two(b, ("NAME PROJECT", A::RenameProject), ("TEMPLATE: SKETCH", A::Template(0)), &mut y);
    two(b, ("TEMPLATE: BEAT", A::Template(1)), ("TEMPLATE: HOUSE", A::Template(2)), &mut y);
    let running = st.export.is_some() || !ui.stems.is_empty();
    let info = format!(
        "PROJECT {}{}   FOLDER {}\nAutosave every 30 s; load the (autosave) row after a crash.\nExports: 24-bit stereo 48 kHz WAV in the project's exports folder.\nMixdown needs clips on ARRANGE. Note tracks: BOUNCE to audio or .mid.{}",
        st.p.name,
        if st.dirty { " (unsaved)" } else { "" },
        st.dir.as_ref().and_then(|d| d.file_name()).map(|d| d.to_string_lossy().into_owned()).unwrap_or_else(|| "not saved yet".into()),
        if running { "\nEXPORTING ..." } else { "" }
    );
    b.text((x, y + 2.0, w * 2.0 + 8.0, 340.0 - y - 2.0), &info, 9.0, ink(0.75), 0);
}

/// What a clip on the arrangement holds, drawn inside it: its notes (pitch against height) or its waveform.
/// `budget` caps the cells drawn per frame so a long song stays cheap.
fn arr_preview(b: &mut B, ac: &ArrClip, r: R, scroll: f64, ppb: f32, label_w: f32, budget: &mut usize) {
    const MAX: usize = 260;
    let dark = paper(0.8);
    let (inner_y, inner_h) = (r.1 + 11.0, r.3 - 14.0);
    if inner_h < 6.0 {
        return;
    }
    if let Some(m) = ac.clip.as_midi() {
        if m.notes.is_empty() || m.len <= 0.0 {
            return;
        }
        let (lo, hi) = m.notes.iter().fold((127u8, 0u8), |(l, h), n| (l.min(n.key), h.max(n.key)));
        let span = (hi - lo).max(4) as f32;
        let reps = ((ac.len + ac.offset) / m.len).ceil() as i64;
        'o: for k in 0..reps.min(64) {
            for n in &m.notes {
                if *budget >= MAX {
                    break 'o;
                }
                let beat = ac.start + k as f64 * m.len + n.start - ac.offset;
                if beat < ac.start - 1e-9 || beat >= ac.start + ac.len {
                    continue;
                }
                let x = ARR_X + ((beat - scroll) as f32) * ppb;
                if x < r.0 + label_w || x > r.0 + r.2 - 1.0 {
                    continue;
                }
                let w = ((n.len as f32 * ppb).max(1.5)).min(r.0 + r.2 - x - 1.0);
                let y = inner_y + (1.0 - (n.key - lo) as f32 / span) * (inner_h - 2.0);
                b.rect((x, y, w, 2.0), dark, NONE, 0.0);
                *budget += 1;
            }
        }
    } else if let Some(a) = ac.clip.as_audio() {
        let Some(d) = a.data.as_ref() else { return };
        let cols = ((r.2 / 3.0) as usize).clamp(1, 80);
        let per_beat = 60.0 / a.src_bpm.max(1.0) * d.rate as f64;
        let end_f = (a.end_b * per_beat).min(d.samples.len() as f64);
        let start_f = (a.start_b * per_beat).clamp(0.0, end_f);
        let region = (end_f - start_f).max(1.0);
        let mid = inner_y + inner_h / 2.0;
        for c in 0..cols {
            if *budget >= MAX {
                break;
            }
            if (r.2 * c as f32 / cols as f32) < label_w {
                continue;
            }
            let (f0, f1) = (start_f + region * c as f64 / cols as f64, start_f + region * (c + 1) as f64 / cols as f64);
            let (i0, i1) = (f0 as usize, (f1 as usize).max(f0 as usize + 1).min(d.samples.len()));
            let step = ((i1.saturating_sub(i0)) / 24).max(1);
            let mut pk = 0.0f32;
            let mut i = i0;
            while i < i1 {
                pk = pk.max(d.samples[i].abs());
                i += step;
            }
            let h = (pk.min(1.0) * inner_h * a.gain.min(2.0).max(0.2)).clamp(1.0, inner_h);
            b.rect((r.0 + r.2 * c as f32 / cols as f32, mid - h / 2.0, (r.2 / cols as f32 - 0.5).max(1.0), h), dark, NONE, 0.0);
            *budget += 1;
        }
    }
}
