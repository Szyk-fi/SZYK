//! PODCAST on the wide canvas: five panels of 704 px, ON AIR, MIX, PADS, PROCESS and SHOW. Everything is on a button or
//! slider of 48 px or more; what is drawn and what answers a touch come from the one list `build` returns
//! (`ui_kit::wide_kit`). The header stays in view on every panel: the title, the status, REC and MARK.

use super::dsp::{db_to_lin, lin_to_db, Biquad, Comp, Eq3, Measure};
use super::engine::Shared;
use super::pads::{self, BANKS, BANK_NAMES, MODE_NAMES, PER_BANK};
use super::params::*;
use super::record::clock;
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::wide_kit::*;
use crate::ui_kit::{self, text as draw_text, Face};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;

pub const P_AIR: usize = 0;
pub const P_MIX: usize = 1;
pub const P_PADS: usize = 2;
pub const P_PROC: usize = 3;
pub const P_CLEAN: usize = 4;
pub const P_SHOW: usize = 5;
pub const P_REC: usize = 6;
pub const PANELS: [Panel; 7] = [
    Panel { name: "ON AIR", width: PANEL_W },
    Panel { name: "MIX", width: PANEL_W },
    Panel { name: "PADS", width: PANEL_W },
    Panel { name: "PROCESS", width: PANEL_W },
    Panel { name: "CLEANUP", width: PANEL_W },
    Panel { name: "SHOW", width: PANEL_W },
    Panel { name: "RECORD", width: PANEL_W },
];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: GAP, margin: MARGIN };

/// What a touch on a button does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Rec,
    Pause,
    Mark,
    Bank(usize),
    Pad(usize),
    PadMode,
    PadStop,
    /// a yes/no control flipped
    Toggle(usize),
    /// a stepped control set to one position
    Choice(usize, usize),
    /// the bus source of an input channel stepped on
    Src(usize),
    /// the channel the knobs and the PROCESS panel work on
    Chan(usize),
    Preset(usize),
    /// the master's limiter ceiling stepped on
    Ceil,
    Master,
    Export,
    /// export the last take as MP3 (cancels while it runs)
    Mp3,
    /// a RECORD QUALITY preset (0 VOICE SMALL, 1 STANDARD, 2 HIGH, 3 CUSTOM: leaves the settings as they are)
    RecPreset(usize),
    NameShow,
    NameEpisode,
    ClearMarks,
    Reload,
    /// rename the selected channel / the selected pad (opens the keyboard)
    NameChan,
    NamePad,
    /// learn the room tone of the selected channel / forget it
    Learn,
    Forget,
    Key(char),
    KeySpace,
    KeyBack,
    KeyDone,
    KeyCancel,
}

/// What the keyboard is typing a name for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kb {
    Chan(usize),
    Pad(usize),
    Show,
    Episode,
}

pub const C_LUFS: usize = 1000;
pub const C_METERS: usize = 1001;
pub const C_FADER: usize = 1010; // + channel, 7 is the master
pub const C_EQ: usize = 1020;
pub const C_COMP: usize = 1021;
pub const C_WAVE: usize = 1030;
pub const C_CLEANMETER: usize = 1040;
pub const C_MP3BAR: usize = 1050;

/// The last take, as the SHOW panel draws it.
#[derive(Clone, Debug, Default)]
pub struct LastTake {
    pub dir: PathBuf,
    pub name: String,
    pub secs: f32,
    pub wave: Vec<(f32, f32)>,
    pub markers: Vec<f64>,
    pub measure: Option<Measure>,
    pub after: Option<Measure>,
    pub final_secs: f32,
    /// what it was written as, short: "24B 48K"
    pub format: String,
}

pub struct Model<'a> {
    pub sh: &'a Shared,
    pub bank: usize,
    pub sel_pad: usize,
    pub sel_ch: usize,
    pub status: &'a str,
    pub srcs: &'a [String],
    pub armed: bool,
    pub markers: usize,
    pub last: Option<&'a LastTake>,
    pub left_min: u64,
    pub busy: bool,
    pub take_no: usize,
    pub kb: Option<(Kb, &'a str)>,
    pub armed_fader: Option<usize>,
    pub show_name: &'a str,
    pub episode: &'a str,
    pub mp3_busy: bool,
    pub mp3_frac: f32,
    /// the bitrate an export in progress (or the last one) fell back from, 0 = none
    pub mp3_fell: u32,
    /// RECORD QUALITY, the channels a take would have a stem for, and the bytes free on the card
    pub rec_fmt: super::record::RecFormat,
    pub rec_stems: usize,
    pub rec_free: u64,
    pub engine_rate: u32,
    pub focus_label: String,
}

/// A fader's range: top of the track is +12 dB, the bottom is off (-60).
pub fn fader_db(fy: f32) -> f32 {
    let n = 1.0 - fy.clamp(0.0, 1.0);
    -60.0 + n * 72.0
}

pub fn fader_fy(db: f32) -> f32 {
    1.0 - ((db + 60.0) / 72.0).clamp(0.0, 1.0)
}

pub fn res_of(p: usize) -> i32 {
    steps(p)
}

fn sl(b: &mut Build<Act>, m: &Model, r: Rect, p: usize, label: &str) {
    let n = m.sh.n(p);
    let res = res_of(p);
    b.slider(r, p, label, &show(p, m.sh.p(p)), n, res, (n * (res - 1) as f32).round() as i32, 0);
}

fn short_src(s: &str) -> String {
    let u = s.to_uppercase();
    if u == "NONE" || u.is_empty() {
        "NO INPUT".to_string()
    } else if u.chars().count() > 9 {
        u.chars().take(9).collect()
    } else {
        u
    }
}

pub fn rec_label(m: &Model) -> String {
    if m.armed {
        "TAP TO STOP".to_string()
    } else if m.sh.rec_on.load(Relaxed) {
        format!("STOP {}", clock(m.sh.recording_secs()))
    } else {
        "REC".to_string()
    }
}

pub fn build(m: &Model) -> Vec<Wd<Act>> {
    let mut b = Build::new();
    if let Some((kb, buf)) = m.kb {
        keyboard(&mut b, kb, buf);
        return b.ws;
    }
    header(&mut b, m);
    air(&mut b, m);
    mix(&mut b, m);
    pads_panel(&mut b, m);
    process(&mut b, m);
    cleanup(&mut b, m);
    show_panel(&mut b, m);
    rec_panel(&mut b, m);
    b.ws
}

fn header(b: &mut Build<Act>, m: &Model) {
    let rec = m.sh.rec_on.load(Relaxed);
    b.fixed_text(Rect::new(8, 0, 148, ROW), "PODCAST", Tone::Accent, true);
    let line = if !m.status.is_empty() {
        m.status.to_string()
    } else if rec {
        if m.sh.rec_pause.load(Relaxed) { "PAUSED".to_string() } else { "ON AIR".to_string() }
    } else {
        format!("READY  {} MIN LEFT", m.left_min)
    };
    b.fixed_text(Rect::new(164, 12, 250, 28), &line, if rec || !m.status.is_empty() { Tone::Plain } else { Tone::Quiet }, false);
    b.fixed_btn(Rect::new(424, 0, 216, ROW), &rec_label(m), Act::Rec, rec, if rec { Tone::Accent } else { Tone::Plain });
    b.fixed_btn(Rect::new(648, 0, 144, ROW), "MARK", Act::Mark, false, Tone::Plain);
}

fn air(b: &mut Build<Act>, m: &Model) {
    let px = panel_x(P_AIR);
    let rec = m.sh.rec_on.load(Relaxed);
    b.btn(span(P_AIR, 0, 4, 0, TOP, 2, 1), &rec_label(m), Act::Rec, rec, if rec { Tone::Accent } else { Tone::Plain });
    b.btn(cell(P_AIR, 2, 4, 0, TOP), if m.sh.rec_pause.load(Relaxed) { "RESUME" } else { "PAUSE" }, Act::Pause, m.sh.rec_pause.load(Relaxed), Tone::Plain);
    b.btn(cell(P_AIR, 3, 4, 0, TOP), "MARK", Act::Mark, false, Tone::Plain);
    b.custom(Rect::new(px, TOP + PITCH, 420, 3 * PITCH - 2), C_LUFS, false);
    b.custom(Rect::new(px + 436, TOP + PITCH, 268, 3 * PITCH - 2), C_METERS, false);
    b.btn(cell(P_AIR, 0, 4, 4, TOP), "DUCK MUSIC", Act::Toggle(G_DUCK_ON), m.sh.on(G_DUCK_ON), Tone::Plain);
    sl(b, m, cell(P_AIR, 1, 4, 4, TOP), G_DUCK_AMT, "DEPTH");
    sl(b, m, cell(P_AIR, 2, 4, 4, TOP), G_DUCK_REL, "RELEASE");
    sl(b, m, cell(P_AIR, 3, 4, 4, TOP), G_CEIL, "CEILING");
    let d = if rec { format!("TAKE {:03}  {} MARKS  {} MIN LEFT", m.take_no, m.markers, m.left_min) } else { format!("NEXT TAKE {:03}  {} MIN LEFT", m.take_no, m.left_min) };
    b.text(Rect::new(px, TOP + 5 * PITCH, 220, ROW), &d, if m.left_min < 10 { Tone::Accent } else { Tone::Quiet }, false);
    b.btn(Rect::new(px + 228, TOP + 5 * PITCH, 170, ROW), "TOUCH-ARM", Act::Toggle(G_FADER_LOCK), m.sh.on(G_FADER_LOCK), Tone::Plain);
    sl(b, m, Rect::new(px + 406, TOP + 5 * PITCH, 298, ROW), G_FADER_RATIO, "FADER SPEED");
    b.text(Rect::new(px, TOP + 5 * PITCH + ROW + 4, 704, 18), &latency_note(m.sh), Tone::Quiet, false);
}

fn mix(b: &mut Build<Act>, m: &Model) {
    let px = panel_x(P_MIX);
    for c in 0..=N_CH {
        let x = px + c as i32 * 88;
        let name = if c == N_CH { "MASTER".to_string() } else { m.sh.ch_name(c).to_uppercase() };
        b.btn(Rect::new(x, TOP, 84, ROW), &name, Act::Chan(c), m.sel_ch == c, Tone::Plain);
        b.custom(Rect::new(x, TOP + 50, 84, 200), C_FADER + c, true);
        let mute = if c == N_CH { G_MMUTE } else { cp(c, C_MUTE) };
        b.btn(Rect::new(x, TOP + 252, 84, ROW), "MUTE", Act::Toggle(mute), m.sh.on(mute), Tone::Plain);
    }
    // the platter hint: what it rides now, how to make it finer, and what pans the view instead
    let hint = format!("PLATTER RIDES {}   L1 = FINE   0 DB DETENT   (PAN THE VIEW WITH R1, THE EDGES AND THE BAR)", m.focus_label);
    b.text(Rect::new(px, TOP + 302, 704, 18), &hint, Tone::Quiet, false);
}

fn pads_panel(b: &mut Build<Act>, m: &Model) {
    for k in 0..BANKS {
        b.btn(cell(P_PADS, k, 4, 0, TOP), BANK_NAMES[k], Act::Bank(k), m.bank == k, Tone::Plain);
    }
    for k in 0..PER_BANK {
        let i = m.bank * PER_BANK + k;
        let (c, r) = (k % 4, k / 4);
        let mode = m.sh.pad_mode[i].load(Relaxed) as usize;
        let tone = if m.sel_pad == i { Tone::Accent } else { Tone::Plain };
        let right = ["ONE", "LOOP", "HOLD", "TGL"][mode.min(3)].to_string();
        b.push(span(P_PADS, c, 4, 1 + 2 * r, TOP, 1, 2), Kind::Btn { label: m.sh.pad_name(i).to_uppercase(), right, on: m.sh.pad_on[i].load(Relaxed), tone, left: false }, Some(Act::Pad(i)));
    }
    sl(b, m, cell(P_PADS, 0, 5, 5, TOP), G_PAD_LEVEL, "PAD LEVEL");
    let mode = m.sh.pad_mode[m.sel_pad.min(pads::N_PADS - 1)].load(Relaxed) as usize;
    b.btn(cell(P_PADS, 1, 5, 5, TOP), MODE_NAMES[mode.min(3)], Act::PadMode, false, Tone::Plain);
    b.btn(cell(P_PADS, 2, 5, 5, TOP), "DUCK MUSIC", Act::Toggle(G_PAD_DUCK), m.sh.on(G_PAD_DUCK), Tone::Plain);
    b.btn(cell(P_PADS, 3, 5, 5, TOP), "STOP ALL", Act::PadStop, false, Tone::Plain);
    b.btn(cell(P_PADS, 4, 5, 5, TOP), "NAME", Act::NamePad, false, Tone::Plain);
}

fn process(b: &mut Build<Act>, m: &Model) {
    let px = panel_x(P_PROC);
    let ch = m.sel_ch.min(N_CH - 1);
    for c in 0..N_CH {
        b.btn(cell(P_PROC, c, 8, 0, TOP), &m.sh.ch_name(c).to_uppercase(), Act::Chan(c), ch == c, Tone::Plain);
    }
    b.btn(cell(P_PROC, 7, 8, 0, TOP), "NAME", Act::NameChan, false, Tone::Quiet);
    let cur = m.sh.pick(cp(ch, C_PRESET));
    for k in 0..PRESET_NAMES.len() {
        b.btn(cell(P_PROC, k, 8, 1, TOP), PRESET_NAMES[k], Act::Preset(k), cur == k, Tone::Plain);
    }
    if ch < N_SRC {
        let s = m.srcs.get(ch).map(|s| short_src(s)).unwrap_or_default();
        b.btn(cell(P_PROC, 6, 8, 1, TOP), &s, Act::Src(ch), false, Tone::Quiet);
    }
    b.btn(cell(P_PROC, 7, 8, 1, TOP), "ON", Act::Toggle(cp(ch, C_ON)), m.sh.on(cp(ch, C_ON)), Tone::Plain);
    b.custom(Rect::new(px, TOP + 2 * PITCH, 348, 98), C_EQ, false);
    b.custom(Rect::new(px + 356, TOP + 2 * PITCH, 348, 98), C_COMP, false);
    let ids = [C_HPF, C_GATE, C_THR, C_RATIO, C_MAKE, C_DEESS, C_LOW, C_MID, C_HIGH, C_PAN];
    let names = ["HIGH-PASS", "GATE", "COMP THR", "RATIO", "MAKEUP", "DE-ESS", "LOW", "MID", "HIGH", "PAN"];
    for (n, k) in ids.iter().enumerate() {
        sl(b, m, cell(P_PROC, n % 5, 5, 4 + n / 5, TOP), cp(ch, *k), names[n]);
    }
}

fn cleanup(b: &mut Build<Act>, m: &Model) {
    let ch = m.sel_ch.min(N_CH - 1);
    for c in 0..N_CH {
        b.btn(cell(P_CLEAN, c, 7, 0, TOP), &m.sh.ch_name(c).to_uppercase(), Act::Chan(c), ch == c, Tone::Plain);
    }
    let eng = m.sh.pick(cp(ch, C_ENGINE));
    b.btn(span(P_CLEAN, 0, 4, 1, TOP, 2, 1), "CLASSIC (SPECTRAL)", Act::Choice(cp(ch, C_ENGINE), 0), eng == 0, Tone::Plain);
    b.btn(span(P_CLEAN, 2, 4, 1, TOP, 2, 1), "RNNOISE (LEARNED)", Act::Choice(cp(ch, C_ENGINE), 1), eng == 1, Tone::Plain);
    let learning = m.sh.learn_left[ch].get() > 0.0;
    b.btn(cell(P_CLEAN, 0, 4, 2, TOP), "CLEANUP", Act::Toggle(cp(ch, C_CLEAN)), m.sh.on(cp(ch, C_CLEAN)), Tone::Accent);
    b.btn(cell(P_CLEAN, 1, 4, 2, TOP), if learning { "LEARNING..." } else { "LEARN ROOM TONE" }, Act::Learn, learning, if eng == 0 { Tone::Plain } else { Tone::Quiet });
    b.btn(cell(P_CLEAN, 2, 4, 2, TOP), "A/B COMPARE", Act::Toggle(cp(ch, C_AB)), m.sh.on(cp(ch, C_AB)), Tone::Plain);
    b.btn(cell(P_CLEAN, 3, 4, 2, TOP), "FORGET TONE", Act::Forget, false, Tone::Quiet);
    b.custom(span(P_CLEAN, 0, 1, 3, TOP, 1, 1), C_CLEANMETER, false);
    let ids = [C_PURIFY, C_DEREV, C_DEPLO, C_WET];
    let names = if eng == 0 { ["PURIFY", "DE-REVERB", "DE-PLOSIVE", "DRY/WET"] } else { ["STRENGTH", "DE-REVERB", "DE-PLOSIVE", "DRY/WET"] };
    for (n, k) in ids.iter().enumerate() {
        sl(b, m, cell(P_CLEAN, n, 4, 4, TOP), cp(ch, *k), names[n]);
    }
    let note = if eng == 0 {
        "CLASSIC: SPECTRAL SIGNAL PROCESSING, NOT A NEURAL NETWORK. BEST ON STEADY NOISE (FANS, HISS, HUM) WITH A LEARNED ROOM TONE. RUNS ON THE DEVICE; NOTHING LEAVES IT."
    } else {
        "RNNOISE: A SMALL NEURAL NETWORK TRAINED ON SPEECH AND NOISE (XIPH, BSD-3). RUNS ON THE DEVICE; NOTHING LEAVES IT. STRUGGLES WITH A VOICE OVER MUSIC."
    };
    b.text(Rect::new(panel_x(P_CLEAN), TOP + 5 * PITCH, 704, ROW), note, Tone::Quiet, false);
}

const KEYS: [&str; 4] = ["1234567890", "QWERTYUIOP", "ASDFGHJKL-", "ZXCVBNM.'&"];

fn keyboard(b: &mut Build<Act>, kb: Kb, buf: &str) {
    let title = match kb {
        Kb::Chan(_) => "CHANNEL NAME",
        Kb::Pad(_) => "PAD NAME",
        Kb::Show => "SHOW NAME",
        Kb::Episode => "EPISODE TITLE",
    };
    b.fixed_text(Rect::new(50, 6, 700, 40), &format!("{title}: {}_", buf.to_uppercase()), Tone::Accent, true);
    for (r, row) in KEYS.iter().enumerate() {
        for (i, ch) in row.chars().enumerate() {
            b.fixed_btn(Rect::new(50 + i as i32 * 70, 56 + r as i32 * PITCH, 68, ROW), &ch.to_string(), Act::Key(ch), false, Tone::Plain);
        }
    }
    let y = 56 + 4 * PITCH;
    b.fixed_btn(Rect::new(50, y, 138, ROW), "CANCEL", Act::KeyCancel, false, Tone::Quiet);
    b.fixed_btn(Rect::new(192, y, 138, ROW), "DEL", Act::KeyBack, false, Tone::Plain);
    b.fixed_btn(Rect::new(334, y, 208, ROW), "SPACE", Act::KeySpace, false, Tone::Plain);
    b.fixed_btn(Rect::new(546, y, 204, ROW), "DONE", Act::KeyDone, true, Tone::Accent);
}

fn show_panel(b: &mut Build<Act>, m: &Model) {
    let px = panel_x(P_SHOW);
    let info = match m.last {
        Some(l) => {
            let ms = l.measure.map(|x| format!("{} LUFS  {} dBTP  RANGE {:.1} LU", super::show::db_str(x.integrated), super::show::db_str(x.true_peak_db), x.range)).unwrap_or_default();
            let fin = l.after.map(|x| format!("   FINAL {} LUFS {} dBTP", super::show::db_str(x.integrated), super::show::db_str(x.true_peak_db))).unwrap_or_default();
            format!("{} {}  {}   {}{}", l.name, l.format, clock(l.secs as f64), ms, fin)
        }
        None => "NO TAKE YET. RECORD ONE, OR IT SHOWS THE LAST ONE ON THE CARD".to_string(),
    };
    // the rows of this panel are laid out by hand: 20 + 40 px of text and waveform, then six rows of 48
    let row = |k: i32| TOP + 46 + 50 * k;
    b.text(Rect::new(px, TOP, 704, 20), &info, Tone::Plain, false);
    b.custom(Rect::new(px, TOP + 20, 704, 24), C_WAVE, false);
    let t = m.sh.pick(G_TARGET);
    let col = |c: i32, n: i32| -> (i32, i32) {
        let gap = 8;
        let w = (704 - gap * (n - 1)) / n;
        (px + c * (w + gap), w)
    };
    for i in 0..4 {
        let (x, w) = col(i, 4);
        b.btn(Rect::new(x, row(0), w, ROW), &format!("{} LUFS", TARGET_NAMES[i as usize]), Act::Choice(G_TARGET, i as usize), t == i as usize, Tone::Plain);
    }
    let (x0, w0) = col(0, 4);
    let (x1, w1) = col(1, 4);
    b.btn(Rect::new(x0, row(1), x1 + w1 - x0, ROW), if m.busy { "WORKING..." } else { "MASTER TO TARGET" }, Act::Master, m.busy, Tone::Accent);
    let _ = w0;
    for (c, (label, act)) in [("CHAPTERS", Act::Export), ("CLEAR MARKS", Act::ClearMarks)].into_iter().enumerate() {
        let (x, w) = col(2 + c as i32, 4);
        b.btn(Rect::new(x, row(1), w, ROW), label, act, false, Tone::Plain);
    }
    // MP3: the rate, then export, stems, and the names the tags carry
    let rate = m.sh.pick(G_MP3_RATE);
    for i in 0..5 {
        let (x, w) = col(i, 5);
        let label = if i == 4 { "VBR".to_string() } else { format!("{} K", super::mp3::RATE_NAMES[i as usize]) };
        b.btn(Rect::new(x, row(2), w, ROW), &label, Act::Choice(G_MP3_RATE, i as usize), rate == i as usize, Tone::Plain);
    }
    let (x, w) = col(0, 5);
    let label = if m.mp3_busy { format!("CANCEL MP3  {:.0}%", m.mp3_frac * 100.0) } else { "EXPORT MP3".to_string() };
    b.btn(Rect::new(x, row(3), w, ROW), &label, Act::Mp3, m.mp3_busy, Tone::Accent);
    let (x, w) = col(1, 5);
    b.btn(Rect::new(x, row(3), w, ROW), "WITH STEMS", Act::Toggle(G_MP3_STEMS), m.sh.on(G_MP3_STEMS), Tone::Plain);
    let (x, w) = col(2, 5);
    let name: String = m.show_name.to_uppercase().chars().take(9).collect();
    b.btn(Rect::new(x, row(3), w, ROW), &if name.is_empty() { "SHOW NAME".to_string() } else { format!("SHOW: {name}") }, Act::NameShow, false, Tone::Plain);
    let (x, w) = col(3, 5);
    let ep: String = m.episode.to_uppercase().chars().take(9).collect();
    b.btn(Rect::new(x, row(3), w, ROW), &if ep.is_empty() { "EPISODE".to_string() } else { format!("EP: {ep}") }, Act::NameEpisode, false, Tone::Plain);
    let (x, w) = col(4, 5);
    b.btn(Rect::new(x, row(3), w, ROW), "LIMITER", Act::Toggle(G_LIMIT), m.sh.on(G_LIMIT), Tone::Plain);
    b.custom(Rect::new(px, row(4) - 2, 704, 8), C_MP3BAR, false);
    b.btn(cell_in(px, 0, 5, row(4) + 6), "AUTO-TRIM", Act::Toggle(G_TRIM), m.sh.on(G_TRIM), Tone::Plain);
    let (x, w) = col(1, 5);
    sl(b, m, Rect::new(x, row(4) + 6, w, ROW), G_HEAD, "HEAD");
    let (x, w) = col(2, 5);
    sl(b, m, Rect::new(x, row(4) + 6, w, ROW), G_TAIL, "TAIL");
    let (x, w) = col(3, 5);
    b.btn(Rect::new(x, row(4) + 6, w, ROW), "RELOAD PADS", Act::Reload, false, Tone::Plain);
    let note = mp3_note(m);
    if !note.is_empty() {
        b.text(Rect::new(px, row(4) + 6 + ROW + 2, 704, 18), &note, Tone::Accent, false);
    }
}

/// The line under the MP3 buttons: a rate that is too long for the memory budget and goes out at 320, or a master whose
/// true peak is above the -1.0 dBTP an MP3 wants (the WAV is not touched).
pub(crate) fn mp3_note(m: &Model) -> String {
    let Some(l) = m.last else { return String::new() };
    let q = super::mp3::Quality::from_index(m.sh.pick(G_MP3_RATE));
    let minutes = l.secs.max(l.final_secs) / 60.0;
    let used = super::mp3::fit_quality(q, 2, minutes, super::mp3::MEMORY_BUDGET_MB);
    if let Some(n) = super::mp3::fallback_note(q, used) {
        return n;
    }
    if m.mp3_fell > 0 {
        return format!("{} KBPS TOO LONG FOR RAM - USING 320", m.mp3_fell);
    }
    match l.after.or(l.measure) {
        Some(x) if x.true_peak_db > MP3_CEILING_DB + 0.05 => format!("MASTER PEAKS AT {} DBTP, ABOVE {:.1}: THE MP3 MAY CLIP", super::show::db_str(x.true_peak_db), MP3_CEILING_DB),
        _ => String::new(),
    }
}

/// The ceiling an MP3 export wants of the master, dBTP. The master's limiter ceiling defaults to it.
pub const MP3_CEILING_DB: f32 = -1.0;

/// The line under the ON AIR panel: what the monitor is late by and how to avoid it.
pub(crate) fn latency_note(sh: &Shared) -> String {
    let rate = sh.rate.load(Relaxed).max(8000) as f32;
    let ms = sh.lat_master.load(Relaxed) as f32 / rate * 1000.0;
    format!("MONITOR {ms:.0} MS LATE - USE THE MIC'S DIRECT MONITORING FOR ZERO LATENCY")
}

/// RECORD QUALITY: the presets, the depth, the rate, the stems and the master; and what that costs on the card.
fn rec_panel(b: &mut Build<Act>, m: &Model) {
    let px = panel_x(P_REC);
    let f = m.rec_fmt;
    let col = |c: i32, n: i32| -> (i32, i32) {
        let gap = 8;
        let w = (704 - gap * (n - 1)) / n;
        (px + c * (w + gap), w)
    };
    let cur = f.preset_of();
    for k in 0..4 {
        let (x, w) = col(k as i32, 4);
        b.btn(Rect::new(x, TOP, w, ROW), super::record::PRESET_NAMES[k], Act::RecPreset(k), cur == k, if k == 3 { Tone::Quiet } else { Tone::Plain });
    }
    for k in 0..3 {
        let (x, w) = col(k as i32, 3);
        b.btn(Rect::new(x, TOP + PITCH, w, ROW), super::record::DEPTH_NAMES[k], Act::Choice(G_REC_DEPTH, k), f.depth.index() == k, Tone::Plain);
        b.btn(Rect::new(x, TOP + 2 * PITCH, w, ROW), super::record::RATE_NAMES[k], Act::Choice(G_REC_RATE, k), m.sh.pick(G_REC_RATE) == k, Tone::Plain);
    }
    let (x, w) = col(0, 4);
    b.btn(Rect::new(x, TOP + 3 * PITCH, w, ROW), "ALL STEMS", Act::Choice(G_REC_STEMS, 1), f.stems, Tone::Plain);
    let (x, w) = col(1, 4);
    b.btn(Rect::new(x, TOP + 3 * PITCH, w, ROW), "MASTER ONLY", Act::Choice(G_REC_STEMS, 0), !f.stems, Tone::Plain);
    let (x, w) = col(2, 4);
    b.btn(Rect::new(x, TOP + 3 * PITCH, w, ROW), "STEMS MONO", Act::Choice(G_REC_STEREO, 0), !f.stems_stereo, if f.stems { Tone::Plain } else { Tone::Quiet });
    let (x, w) = col(3, 4);
    b.btn(Rect::new(x, TOP + 3 * PITCH, w, ROW), "STEMS STEREO", Act::Choice(G_REC_STEREO, 1), f.stems_stereo, if f.stems { Tone::Plain } else { Tone::Quiet });
    let (x, w) = col(0, 4);
    b.btn(Rect::new(x, TOP + 4 * PITCH, w, ROW), "MASTER STEREO", Act::Choice(G_REC_MMONO, 0), !f.master_mono, Tone::Plain);
    let (x, w) = col(1, 4);
    b.btn(Rect::new(x, TOP + 4 * PITCH, w, ROW), "MASTER MONO", Act::Choice(G_REC_MMONO, 1), f.master_mono, Tone::Plain);
    let (low, tone) = (rec_low(m), if rec_low(m) { Tone::Accent } else { Tone::Plain });
    b.text(Rect::new(px, TOP + 5 * PITCH, 704, ROW), &rec_estimate(m), tone, false);
    let _ = low;
}

/// Less than ten minutes left on the card with this setting.
pub(crate) fn rec_low(m: &Model) -> bool {
    m.rec_free > 0 && super::record::minutes_left_fmt(m.rec_free, &m.rec_fmt, m.rec_stems) < 10
}

/// The size of a minute and what is left of the card, for the setting and the channels that are on now.
pub(crate) fn rec_estimate(m: &Model) -> String {
    let f = m.rec_fmt;
    let files = f.files(m.rec_stems);
    let mb = f.mb_per_min(m.rec_stems);
    let hours = if m.rec_free == 0 { None } else { Some(m.rec_free as f64 / f.bytes_per_sec(m.rec_stems).max(1) as f64 / 3600.0) };
    let left = match hours {
        Some(h) if h < 10.0 / 60.0 => format!("ONLY {:.0} MIN LEFT ON THE CARD", h * 60.0),
        Some(h) => format!("{h:.1} HOURS LEFT ON THE CARD"),
        None => "CARD SPACE UNKNOWN".to_string(),
    };
    let up = if f.rate > m.engine_rate { format!("   {} KHZ FILES FROM A {} KHZ DESK: NOTHING NEW ABOVE {} KHZ", f.rate / 1000, m.engine_rate / 1000, m.engine_rate / 2000) } else { String::new() };
    format!("{}  {} FILES  {:.0} MB A MINUTE  {}{}", f.label(), files, mb, left, up)
}

fn cell_in(px: i32, c: i32, n: i32, y: i32) -> Rect {
    let gap = 8;
    let w = (704 - gap * (n - 1)) / n;
    Rect::new(px + c * (w + gap), y, w, ROW)
}

// ------------------------------------------------------------------------------------------------ painting

pub struct Paint<'a> {
    pub sh: &'a Shared,
    pub sel_ch: usize,
    pub last: Option<&'a LastTake>,
    pub secs: f32,
    pub armed: Option<usize>,
    pub lock: bool,
    pub names: &'a [String],
    /// the MP3 export: None when idle, else the fraction done
    pub mp3: Option<f32>,
}

fn tile(c: &mut Canvas, r: Rect) {
    ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
}

fn level_y(db: f32, y: i32, h: i32, lo: f32) -> i32 {
    y + h - (((db - lo) / (0.0 - lo)).clamp(0.0, 1.0) * h as f32) as i32
}

/// Paint one of the app's own widgets; `r` is in window coordinates.
pub fn paint_custom(c: &mut Canvas, r: Rect, id: usize, p: &Paint) {
    match id {
        C_LUFS => lufs(c, r, p),
        C_METERS => meters(c, r, p),
        C_EQ => eq_graph(c, r, p),
        C_COMP => comp_graph(c, r, p),
        C_WAVE => wave(c, r, p),
        C_CLEANMETER => cleanup_meter(c, r, p),
        C_MP3BAR => mp3_bar(c, r, p),
        i if (C_FADER..C_FADER + 8).contains(&i) => fader(c, r, i - C_FADER, p),
        _ => {}
    }
}

fn lufs(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let sh = p.sh;
    let st = sh.short_term.get();
    let target = TARGETS[sh.pick(G_TARGET).min(3)];
    let near = st > -90.0 && (st - target).abs() <= 1.5;
    let col = if near { accent() } else { INK };
    let txt = if st > -90.0 { format!("{st:.1}") } else { "--.-".to_string() };
    draw_text(c, "SHORT TERM LUFS", r.x + 16, r.y + 26, Face::S14, DIM, -1, 1.0);
    draw_text(c, &format!("TARGET {target:.0}"), r.x + r.w - 16, r.y + 26, Face::S14, DIM, 1, 1.0);
    draw_text(c, &txt, r.x + r.w / 2, r.y + 70, Face::C46, col, 0, 0.0);
    // the bar: -40 to -6 LUFS
    let (bx, bw, by) = (r.x + 16, r.w - 32, r.y + 84);
    c.rect(bx, by, bw, 14, LINE);
    let pos = |v: f32| bx + (((v + 40.0) / 34.0).clamp(0.0, 1.0) * bw as f32) as i32;
    if st > -90.0 {
        c.rect(bx, by, (pos(st) - bx).max(1), 14, col);
    }
    c.rect(pos(target) - 1, by - 5, 3, 24, WHITE);
    // the three other readings
    let cols = [("MOMENTARY", sh.momentary.get()), ("INTEGRATED", sh.integrated.get()), ("TRUE PEAK", sh.true_peak.get())];
    for (k, (name, v)) in cols.iter().enumerate() {
        let x = r.x + 16 + k as i32 * ((r.w - 32) / 3);
        draw_text(c, name, x, r.y + r.h - 28, Face::S14, DIM, -1, 1.0);
        let s = if *v > -90.0 { format!("{v:.1}") } else { "--".to_string() };
        let hot = k == 2 && *v > -1.0;
        draw_text(c, &s, x, r.y + r.h - 8, Face::M14, if hot { accent() } else { INK }, -1, 0.0);
    }
}

fn meters(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let n = N_CH + 1;
    let (x0, y0, h) = (r.x + 14, r.y + 14, r.h - 44);
    let w = (r.w - 28) / n as i32;

    for k in 0..n {
        let x = x0 + k as i32 * w;
        c.rect(x + 4, y0, w - 8, h, LINE);
        let db = lin_to_db(p.sh.peak[k].get());
        let top = level_y(db, y0, h, -60.0);
        let col = if db > -3.0 { accent() } else { INK };
        if db > -60.0 {
            c.rect(x + 4, top, w - 8, y0 + h - top, col);
        }
        if k < N_CH {
            let gr = p.sh.comp_red[k].get().min(20.0) / 20.0;
            if gr > 0.01 {
                c.rect(x + 4, y0, (w - 8) / 3, (gr * h as f32) as i32, accent());
            }
        }
        let tag: String = if k < N_CH { p.names.get(k).map(|n| n.chars().take(3).collect::<String>().to_uppercase()).unwrap_or_default() } else { "MST".to_string() };
        draw_text(c, &tag, x + w / 2, r.y + r.h - 14, Face::S14, if k == p.sel_ch { accent() } else { DIM }, 0, 0.0);
    }
}

fn fader(c: &mut Canvas, r: Rect, ch: usize, p: &Paint) {
    tile(c, r);
    let locked = p.lock && p.armed != Some(ch);
    if p.armed == Some(ch) {
        c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 2.0, accent());
    }
    let (lvl, mute) = if ch == N_CH { (p.sh.p(G_MASTER) * 2.5, p.sh.on(G_MMUTE)) } else { (p.sh.p(cp(ch, C_LEVEL)), p.sh.on(cp(ch, C_MUTE)) || !p.sh.on(cp(ch, C_ON))) };
    // the master's own range is -24..+6; the picture shows it on the channel scale
    let db = if ch == N_CH { p.sh.p(G_MASTER) } else { lvl };
    let fy = if ch == N_CH { 1.0 - ((db + 24.0) / 30.0).clamp(0.0, 1.0) } else { fader_fy(db) };
    let (ty, th) = (r.y + 8, r.h - 28);
    let tx = r.x + 22;
    c.rect(tx, ty, 4, th, LINE);
    let ky = ty + (fy * th as f32) as i32;
    c.rect(tx, ky, 4, ty + th - ky, if mute { DIM } else { accent() });
    c.rect(tx - 12, ky - 4, 28, 8, if mute || locked { DIM } else { INK });
    // the level next to it
    let db_pk = lin_to_db(p.sh.peak[ch].get());
    let top = level_y(db_pk, ty, th, -60.0);
    if db_pk > -60.0 {
        c.rect(r.x + r.w - 26, top, 8, ty + th - top, if db_pk > -3.0 { accent() } else { INK });
    }
    c.rect(r.x + r.w - 26, ty, 1, th, LINE);
    let s = if ch < N_CH && lvl <= -59.5 { "-INF".to_string() } else { format!("{db:+.0}") };
    draw_text(c, &s, r.x + r.w / 2, r.y + r.h - 5, Face::S14, if mute { DIM } else { INK }, 0, 0.0);
}

fn eq_graph(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let ch = p.sel_ch.min(N_CH - 1);
    let s = p.sh.strip_set(ch);
    let sr = 48_000.0;
    let mut eq = Eq3::new(sr);
    eq.set(s.low, s.mid, s.high);
    let mut hp = Biquad::identity();
    hp.hpf(sr, s.hpf_hz.max(20.0), 0.707);
    let (x, y, w, h) = (r.x + 10, r.y + 10, r.w - 20, r.h - 20);
    c.rect(x, y + h / 2, w, 1, LINE);
    let mut prev: Option<(f32, f32)> = None;
    for i in 0..w {
        let f = 20.0 * 1000f32.powf(i as f32 / (w - 1) as f32);
        let db = (eq.response_db(f) + if s.hpf_hz > 21.0 { hp.response_db(sr, f) } else { 0.0 }).clamp(-15.0, 15.0);
        let py = y as f32 + h as f32 / 2.0 - db / 15.0 * (h as f32 / 2.0);
        if let Some((px, pyy)) = prev {
            c.line(px, pyy, (x + i) as f32, py, 2.0, accent());
        }
        prev = Some(((x + i) as f32, py));
    }
    draw_text(c, "TONE", r.x + 12, r.y + r.h - 6, Face::S14, DIM, -1, 1.0);
}

fn comp_graph(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let ch = p.sel_ch.min(N_CH - 1);
    let s = p.sh.strip_set(ch);
    let (x, y, w, h) = (r.x + 10, r.y + 10, r.w - 20, r.h - 20);
    let m = |db: f32| -> (f32, f32) { (x as f32 + ((db + 60.0) / 60.0).clamp(0.0, 1.0) * w as f32, y as f32 + h as f32 - ((db + 60.0) / 60.0).clamp(0.0, 1.0) * h as f32) };
    let (a, b) = (m(-60.0), m(0.0));
    c.line(a.0, a.1, b.0, b.1, 1.0, LINE);
    let mut prev = None;
    for i in 0..=60 {
        let inp = -60.0 + i as f32;
        let out = Comp::curve_db(s.comp_thr, s.comp_ratio, 6.0, inp) + s.comp_make;
        let (px, _) = m(inp);
        let py = y as f32 + h as f32 - ((out + 60.0) / 60.0).clamp(0.0, 1.0) * h as f32;
        if let Some((qx, qy)) = prev {
            c.line(qx, qy, px, py, 2.0, accent());
        }
        prev = Some((px, py));
    }
    let live = lin_to_db(p.sh.peak[ch].get());
    if live > -60.0 {
        let out = Comp::curve_db(s.comp_thr, s.comp_ratio, 6.0, live) + s.comp_make;
        let (px, _) = m(live);
        let py = y as f32 + h as f32 - ((out + 60.0) / 60.0).clamp(0.0, 1.0) * h as f32;
        c.circle(px, py, 4.0, WHITE);
    }
    draw_text(c, &format!("COMP  -{:.1} dB", p.sh.comp_red[ch].get()), r.x + 12, r.y + r.h - 6, Face::S14, DIM, -1, 1.0);
}

fn wave(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let Some(l) = p.last else {
        draw_text(c, "NO WAVEFORM", r.x + r.w / 2, r.y + r.h / 2 + 5, Face::S14, DIM, 0, 1.0);
        return;
    };
    let (x, y, w, h) = (r.x + 10, r.y + 8, r.w - 20, r.h - 28);
    if l.wave.is_empty() {
        return;
    }
    // one column a pixel, its top and bottom at the exact (fractional) peaks, so the outline of the sound is smooth
    let mid = (y + h / 2) as f32;
    for i in 0..w {
        let (lo, hi) = l.wave[(i as usize * l.wave.len() / w as usize).min(l.wave.len() - 1)];
        let top = mid - hi.clamp(0.0, 1.0) * (h / 2) as f32;
        let bot = mid - lo.clamp(-1.0, 0.0) * (h / 2) as f32;
        c.rect_f((x + i) as f32, top, 1.0, (bot - top).max(1.0), INK, 1.0);
    }
    for m in &l.markers {
        let mx = x + ((*m as f32 / l.secs.max(0.001)).clamp(0.0, 1.0) * (w - 1) as f32) as i32;
        c.rect(mx, y, 2, h, accent());
    }
    draw_text(c, "0:00", x, r.y + r.h - 6, Face::S14, DIM, -1, 0.0);
    draw_text(c, &clock(l.secs as f64), x + w, r.y + r.h - 6, Face::S14, DIM, 1, 0.0);
}

/// What a touch on a custom widget with `touch` means: a fader's new level, as (parameter, value in real units).
pub fn fader_set(id: usize, fy: f32) -> Option<(usize, f32)> {
    let ch = id.checked_sub(C_FADER)?;
    if ch > N_CH {
        return None;
    }
    if ch == N_CH {
        Some((G_MASTER, -24.0 + (1.0 - fy.clamp(0.0, 1.0)) * 30.0))
    } else {
        let db = fader_db(fy);
        Some((cp(ch, C_LEVEL), if db < -57.0 { -60.0 } else { db }))
    }
}

pub fn db_unused(x: f32) -> f32 {
    db_to_lin(x)
}

fn mp3_bar(c: &mut Canvas, r: Rect, p: &Paint) {
    c.rect(r.x, r.y + 2, r.w, 4, LINE);
    if let Some(f) = p.mp3 {
        c.rect(r.x, r.y + 1, ((f.clamp(0.0, 1.0)) * r.w as f32).round() as i32, 6, accent());
    }
}

/// The line beside NOISE REMOVED: what the selected engine is doing or waiting for (the room tone for the classic one; for
/// RNNoise, that its state is still being built and the classic engine is what is heard until it is there).
pub(crate) fn cleanup_status(sh: &Shared, ch: usize) -> String {
    let rn = sh.pick(cp(ch, C_ENGINE)) == 1;
    let left = sh.learn_left[ch].get();
    if rn && sh.rnn_stage[ch].load(Relaxed) != super::engine::RNN_INSTALLED {
        "RNNOISE LOADING - HEARING CLASSIC".to_string()
    } else if rn {
        "ROOM TONE IS FOR THE CLASSIC ENGINE ONLY".to_string()
    } else if left > 0.0 {
        format!("LEARNING THE ROOM {left:.1} S - STAY QUIET")
    } else if sh.learned[ch].load(Relaxed) {
        "ROOM TONE LEARNED".to_string()
    } else {
        "NO ROOM TONE YET - TRACKING THE FLOOR".to_string()
    }
}

fn cleanup_meter(c: &mut Canvas, r: Rect, p: &Paint) {
    tile(c, r);
    let ch = p.sel_ch.min(N_CH - 1);
    let sh = p.sh;
    let on = sh.on(cp(ch, C_CLEAN)) && !sh.on(cp(ch, C_AB));
    let left = sh.learn_left[ch].get();
    let rn = sh.pick(cp(ch, C_ENGINE)) == 1;
    let removed = if on { sh.clean_red[ch].get().clamp(0.0, 40.0) } else { 0.0 };
    draw_text(c, "NOISE REMOVED", r.x + 16, r.y + 20, Face::S14, DIM, -1, 1.0);
    draw_text(c, &format!("{removed:.1} dB"), r.x + 150, r.y + 20, Face::M14, if on && removed > 0.5 { accent() } else { INK }, -1, 0.0);
    let status = cleanup_status(sh, ch);
    draw_text(c, &status, r.x + 230, r.y + 20, Face::S14, if left > 0.0 { accent() } else { DIM }, -1, 1.0);
    let mode = if sh.on(cp(ch, C_AB)) { "COMPARE: ORIGINAL" } else if sh.on(cp(ch, C_CLEAN)) { if rn && sh.rnn_heard[ch].load(Relaxed) { "RNNOISE ON" } else if rn { "CLASSIC HEARD" } else { "CLASSIC ON" } } else { "CLEANUP OFF" };
    draw_text(c, mode, r.x + r.w - 16, r.y + 20, Face::M14, INK, 1, 1.0);
    let (bx, bw, by) = (r.x + 16, r.w - 32, r.y + r.h - 12);
    c.rect(bx, by, bw, 6, LINE);
    c.rect(bx, by, ((removed / 30.0).clamp(0.0, 1.0) * bw as f32) as i32, 6, accent());
    let _ = (p.armed, p.lock, p.names, p.secs);
}
