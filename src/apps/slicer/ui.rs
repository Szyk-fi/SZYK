//! Slicer's screen: laid out as a list of items in a 784 x 360 space for the
//! shared `Seq` panel (examples/slint_common/seq_panel.slint, the same one Loom
//! draws on), plus what a touch on each of them means. Nothing here is drawn by
//! the Slint side except rectangles and text.
//! kinds used: 0 panel, 1 button, 5 label, 6 region, 8 slider, 9 playhead,
//! 10 scroll bar, 11 tab, 12 bar.

use super::analysis::{note_name, note_short};
use super::engine::{PREVIEW, VOICES};
use super::model::*;
use super::*;
use crate::app::SeqItem;

pub const W: f32 = 784.0;
pub const H: f32 = 360.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

const fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}

impl R {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

const WAVE: R = r(10.0, 50.0, 764.0, 124.0);
const COLS: usize = 191;
const CHIPS: usize = 24;
const LIB_ROWS: usize = 7;
const SET_ROWS: usize = 3;

/// What a touch on a control does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Tab(View),
    Wave,
    Scroll,
    Detect,
    Split,
    Merge,
    Delete,
    PlaySlice,
    PlayClip,
    Zoom(f32),
    Fit,
    Step(P, i32),
    Slider(P),
    Nudge(Edge, i64),
    Mode(Mode),
    Reverse,
    Choke(i32),
    Poly(i32),
    Notes(NoteMode),
    Base(i32),
    Stereo,
    Pad(usize),
    Bank(usize),
    Map(MapMode),
    Deal(Assign),
    ClearPads,
    Chip(usize),
    ChipPage(i32),
    LibRow(usize),
    LibPage(i32),
    LoadClip,
    SetRow(usize),
    LoadSet,
    SaveSet,
    Rec,
    Source(i32),
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Drag {
    #[default]
    None,
    Tap,
    Edge(usize, Edge),
    Cursor,
    Slider(P, R2),
    Scroll(R2),
    Pad(usize),
}

/// `R` without the derive clash on `Default` for `Drag`.
pub type R2 = (i32, i32, i32, i32);

fn pack(r: R) -> R2 {
    (r.x as i32, r.y as i32, r.w as i32, r.h as i32)
}

fn unpack(p: R2) -> R {
    R { x: p.0 as f32, y: p.1 as f32, w: p.2 as f32, h: p.3 as f32 }
}

#[derive(Default)]
pub struct UiState {
    pub hot: Vec<(R, Act)>,
    pub drag: Drag,
    peaks: Vec<f32>,
    key: (u64, usize, usize),
}

impl UiState {
    pub fn invalidate(&mut self) {
        self.key = (0, 0, 0);
    }
    pub fn release(&mut self) {
        self.drag = Drag::None;
    }
}

#[derive(Default)]
struct Canvas {
    items: Vec<SeqItem>,
    hot: Vec<(R, Act)>,
}

impl Canvas {
    #[allow(clippy::too_many_arguments)]
    fn put(&mut self, kind: u8, r: R, tone: u8, text: impl Into<String>, v: f32, on: bool, sel: bool, rgb: u32) {
        self.items.push(SeqItem { kind, x: r.x, y: r.y, w: r.w, h: r.h, tone, text: text.into(), v, v2: 0.0, on, sel, rgb });
    }
    fn button(&mut self, r: R, text: impl Into<String>, on: bool, sel: bool, rgb: u32, act: Act) {
        self.put(1, r, if on { 2 } else { 1 }, text, 0.0, on, sel, rgb);
        self.hot.push((r, act));
    }
    fn label(&mut self, r: R, text: impl Into<String>, tone: u8, align: f32) {
        self.put(5, r, tone, text, align, false, false, 0);
    }
    fn slider(&mut self, r: R, text: impl Into<String>, v: f32, sel: bool, act: Act) {
        self.put(8, r, 1, text, v.clamp(0.0, 1.0), false, sel, 0);
        self.hot.push((r, act));
    }
}

/// A colour per pitch class, so a run of the same note looks alike.
fn pitch_rgb(p: Option<f32>) -> u32 {
    let Some(m) = p else { return 0x808080 };
    let hue = (m.round() as i32).rem_euclid(12) as f32 / 12.0 * 6.0;
    let (s, v) = (0.55f32, 0.95f32);
    let f = hue.fract();
    let (p_, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (rr, gg, bb) = match hue as i32 {
        0 => (v, t, p_),
        1 => (q, v, p_),
        2 => (p_, v, t),
        3 => (p_, q, v),
        4 => (t, p_, v),
        _ => (v, p_, q),
    };
    (((rr * 255.0) as u32) << 16) | (((gg * 255.0) as u32) << 8) | (bb * 255.0) as u32
}

impl SlicerApp {
    fn cols(&mut self, vs: usize, vl: usize) -> Vec<f32> {
        let Some(clip) = self.clip.clone() else { return Vec::new() };
        let key = (clip.id, vs, vl);
        if self.ui.key != key || self.ui.peaks.len() != COLS {
            let mut out = Vec::with_capacity(COLS);
            for k in 0..COLS {
                let a = vs + vl * k / COLS;
                let b = (vs + vl * (k + 1) / COLS).max(a + 1).min(clip.data.len());
                out.push(clip.data.get(a..b).unwrap_or(&[]).iter().fold(0.0f32, |m, x| m.max(x.abs())).min(1.0));
            }
            self.ui.peaks = out;
            self.ui.key = key;
        }
        self.ui.peaks.clone()
    }

    fn frame_at(&self, x: f32) -> usize {
        let (vs, vl) = self.view_range();
        let t = ((x - WAVE.x) / WAVE.w).clamp(0.0, 1.0);
        (vs + (t * vl as f32) as usize).min(self.clip_len())
    }

    pub(super) fn build(&mut self) -> Vec<SeqItem> {
        let mut c = Canvas::default();
        for (i, v) in View::ALL.iter().enumerate() {
            let rect = r(8.0 + i as f32 * 92.0, 2.0, 88.0, 24.0);
            c.put(11, rect, 1, v.name(), 0.0, self.view == *v, false, 0);
            c.hot.push((rect, Act::Tab(*v)));
        }
        let status = if self.busy.load(Acquire) {
            format!("{}...", self.busy_what)
        } else if self.recording() {
            format!("REC {:.1} s", self.sh.rec_len.load(Relaxed) as f32 / 48_000.0)
        } else {
            format!("{} slices \u{B7} {} voices", self.set.slices.len(), self.sh.active.load(Relaxed))
        };
        c.label(r(380.0, 4.0, 396.0, 20.0), status, 2, 2.0);
        match self.view {
            View::Slice => self.build_slice(&mut c),
            View::Pads => self.build_pads(&mut c),
            View::Tone => self.build_tone(&mut c),
            View::File => self.build_file(&mut c),
        }
        let row = self.row_of();
        let foot = if self.msg.1 > 0 {
            (self.msg.0.clone(), 2)
        } else {
            (format!("\u{25B8} {}: {}", Self::row_label(row), self.row_value(row)), 0)
        };
        c.label(r(10.0, 336.0, 764.0, 22.0), foot.0, foot.1, 0.0);
        self.ui.hot = c.hot;
        c.items
    }

    fn build_slice(&mut self, c: &mut Canvas) {
        let focus = self.row_of();
        let len = self.clip_len();
        let (vs, vl) = self.view_range();
        let name = self.clip_ref.as_ref().map_or("No clip".to_string(), |c| c.name.clone());
        c.label(r(10.0, 29.0, 500.0, 18.0), format!("{name}   {:.2} s", self.secs(len)), 1, 0.0);
        c.label(r(510.0, 29.0, 264.0, 18.0), format!("cursor {:.3} s", self.secs(self.cursor)), 0, 2.0);
        c.put(0, WAVE, 0, "", 0.0, false, false, 0);
        c.hot.push((WAVE, Act::Wave));
        if len == 0 {
            c.label(r(WAVE.x, WAVE.y + 50.0, WAVE.w, 24.0), "No clip yet: open FILE to load or record one", 0, 1.0);
        } else {
            let fx = |f: usize| WAVE.x + (f as f32 - vs as f32) / vl as f32 * WAVE.w;
            // Selected slice: a tinted region behind the wave.
            if let Some(s) = self.selected() {
                let (a, b) = (fx(s.start).max(WAVE.x), fx(s.end).min(WAVE.x + WAVE.w));
                if b > a {
                    c.put(6, r(a, WAVE.y, b - a, WAVE.h), 2, "", 0.0, false, false, 0);
                }
            }
            let peaks = self.cols(vs, vl);
            let mid = WAVE.y + WAVE.h / 2.0;
            for (k, p) in peaks.iter().enumerate() {
                let frame = vs + vl * k / COLS + vl / COLS / 2;
                let rgb = match self.set.slice_at(frame) {
                    Some(i) => pitch_rgb(self.set.slices[i].pitch),
                    None => 0x555555,
                };
                let h = (p * (WAVE.h / 2.0 - 2.0)).max(0.5);
                c.put(12, r(WAVE.x + k as f32 * (WAVE.w / COLS as f32), mid - h, 3.0, h * 2.0), 1, "", 0.0, false, false, rgb);
            }
            for (i, s) in self.set.slices.iter().enumerate() {
                if s.end < vs || s.start > vs + vl {
                    continue;
                }
                let sel = i == self.sel;
                if s.start >= vs {
                    c.put(12, r(fx(s.start) - 1.0, WAVE.y, 2.0, WAVE.h), if sel { 2 } else { 1 }, "", 0.0, false, false, 0);
                }
                if sel && s.end <= vs + vl {
                    c.put(12, r(fx(s.end) - 1.0, WAVE.y, 2.0, WAVE.h), 1, "", 0.0, false, false, 0xE8E8E8);
                }
                let (a, b) = (fx(s.start).max(WAVE.x), fx(s.end).min(WAVE.x + WAVE.w));
                if b - a >= 18.0 {
                    let text = if b - a >= 62.0 { self.slice_text(i) } else { format!("{}", i + 1) };
                    c.label(r(a, WAVE.y + WAVE.h + 2.0, b - a, 14.0), text, if sel { 2 } else { 0 }, 1.0);
                }
            }
            if self.cursor >= vs && self.cursor <= vs + vl {
                c.put(12, r(fx(self.cursor) - 1.0, WAVE.y, 2.0, WAVE.h), 1, "", 0.0, false, false, 0x4FC3F7);
            }
            for v in 0..VOICES {
                let p = self.sh.head_pos[v].load(Relaxed);
                if p != u32::MAX && (p as usize) >= vs && (p as usize) <= vs + vl {
                    c.put(9, r(fx(p as usize), WAVE.y, 2.0, WAVE.h), 2, "", 0.0, false, false, 0);
                }
            }
        }
        let bar = r(10.0, 196.0, 764.0, 10.0);
        let mut b = SeqItem { kind: 10, x: bar.x, y: bar.y, w: bar.w, h: bar.h, tone: 9, ..Default::default() };
        b.v = if len > 0 { vs as f32 / len as f32 } else { 0.0 };
        b.v2 = if len > 0 { vl as f32 / len as f32 } else { 1.0 };
        c.items.push(b);
        c.hot.push((bar, Act::Scroll));

        // Detection and zoom.
        let y = 212.0;
        c.button(r(10.0, y, 84.0, 34.0), "DETECT", self.busy.load(Acquire) && self.busy_what == "ANALYSING", false, 0, Act::Detect);
        c.button(r(100.0, y, 34.0, 34.0), "-", false, false, 0, Act::Step(P::Sens, -1));
        c.slider(r(136.0, y, 118.0, 34.0), format!("SENS {}", self.p_text(P::Sens)), self.p_norm(P::Sens), focus == Row::Sens, Act::Slider(P::Sens));
        c.button(r(256.0, y, 34.0, 34.0), "+", false, false, 0, Act::Step(P::Sens, 1));
        c.button(r(300.0, y, 34.0, 34.0), "-", false, false, 0, Act::Step(P::MinLen, -1));
        c.slider(r(336.0, y, 130.0, 34.0), format!("MIN {}", self.p_text(P::MinLen)), self.p_norm(P::MinLen), focus == Row::MinLen, Act::Slider(P::MinLen));
        c.button(r(468.0, y, 34.0, 34.0), "+", false, false, 0, Act::Step(P::MinLen, 1));
        c.button(r(514.0, y, 52.0, 34.0), "ZOOM -", false, false, 0, Act::Zoom(0.5));
        c.button(r(570.0, y, 52.0, 34.0), "ZOOM +", false, focus == Row::Zoom, 0, Act::Zoom(2.0));
        c.button(r(626.0, y, 44.0, 34.0), "FIT", false, false, 0, Act::Fit);

        // Edit and audition.
        let y = 252.0;
        c.button(r(10.0, y, 92.0, 34.0), "PLAY SLICE", false, false, 0, Act::PlaySlice);
        c.button(r(108.0, y, 92.0, 34.0), "PLAY CLIP", false, focus == Row::PlayClip, 0, Act::PlayClip);
        c.button(r(206.0, y, 76.0, 34.0), "SPLIT", false, focus == Row::Cursor, 0, Act::Split);
        c.button(r(286.0, y, 76.0, 34.0), "MERGE", false, focus == Row::Merge, 0, Act::Merge);
        c.button(r(366.0, y, 76.0, 34.0), "DELETE", false, focus == Row::Delete, 0, Act::Delete);
        let step = (vl / 200).max(1) as i64;
        c.button(r(456.0, y, 60.0, 34.0), "ST -", false, focus == Row::Start, 0, Act::Nudge(Edge::Start, -step));
        c.button(r(520.0, y, 60.0, 34.0), "ST +", false, focus == Row::Start, 0, Act::Nudge(Edge::Start, step));
        c.button(r(590.0, y, 60.0, 34.0), "END -", false, focus == Row::End, 0, Act::Nudge(Edge::End, -step));
        c.button(r(654.0, y, 60.0, 34.0), "END +", false, focus == Row::End, 0, Act::Nudge(Edge::End, step));

        // The selected slice.
        let info = match self.selected() {
            Some(s) => {
                let pads = self.set.pads_of(self.sel);
                let pads = if pads.is_empty() { "no pad".to_string() } else { format!("pad {}", pads.iter().take(3).map(|p| (p + 1).to_string()).collect::<Vec<_>>().join(",")) };
                format!(
                    "#{}/{}   {}   {:.3}-{:.3} s ({:.0} ms)   {}   {}",
                    self.sel + 1,
                    self.set.slices.len(),
                    s.pitch.map_or("unpitched".to_string(), |p| format!("{} ({:.0}%)", note_name(p), s.clarity * 100.0)),
                    self.secs(s.start),
                    self.secs(s.end),
                    self.secs(s.len()) * 1000.0,
                    s.tone.mode.name(),
                    pads
                )
            }
            None => "No slice selected: DETECT finds the notes, or tap the wave and SPLIT".to_string(),
        };
        c.label(r(10.0, 296.0, 764.0, 20.0), info, 1, 0.0);
        c.label(r(10.0, 316.0, 764.0, 18.0), "Tap the wave to select and place the cursor; drag a cut line to move it.", 0, 0.0);
    }

    fn pad_text(&self, g: usize) -> (String, u32, bool) {
        match self.set.pads.get(g).copied().flatten() {
            Some(s) => {
                let sl = &self.set.slices[s];
                (format!("{} {}", s + 1, sl.pitch.map_or(String::new(), note_short)), pitch_rgb(sl.pitch), s == self.sel)
            }
            None => (String::from("."), 0, false),
        }
    }

    fn build_pads(&mut self, c: &mut Canvas) {
        let focus = self.row_of();
        for i in 0..16 {
            let (row, col) = (i / 4, i % 4);
            let rect = r(10.0 + col as f32 * 78.0, 34.0 + row as f32 * 62.0, 74.0, 58.0);
            let g = self.global_pad(i);
            let (text, rgb, sel) = self.pad_text(g);
            let slice = self.set.pads.get(g).copied().flatten();
            let live = self.pad_down[i].is_some() || slice.is_some_and(|s| (0..VOICES).any(|v| self.sh.head_slice[v].load(Relaxed) as usize == s && self.sh.head_pos[v].load(Relaxed) != u32::MAX));
            let swap = self.swap_from == Some(g);
            c.button(rect, text, live || swap, sel || (focus == Row::PadSel && i == self.pad_focus), rgb, Act::Pad(i));
        }
        let banks = self.banks();
        for k in 0..banks.min(8) {
            let rect = r(10.0 + k as f32 * 39.0, 286.0, 37.0, 28.0);
            c.put(11, rect, 1, format!("B{}", k + 1), 0.0, k == self.bank, false, 0);
            c.hot.push((rect, Act::Bank(k)));
        }
        c.label(r(10.0, 318.0, 310.0, 16.0), format!("Pads {}-{}", self.bank * BANK + 1, self.bank * BANK + BANK), 0, 0.0);

        for (k, m) in [MapMode::Play, MapMode::Assign, MapMode::Swap, MapMode::Clear].iter().enumerate() {
            c.button(r(330.0 + k as f32 * 112.0, 34.0, 108.0, 32.0), m.name(), self.map_mode == *m, focus == Row::MapMode && self.map_mode == *m, 0, Act::Map(*m));
        }
        c.label(r(330.0, 72.0, 70.0, 28.0), "DEAL", 0, 0.0);
        c.button(r(384.0, 72.0, 96.0, 30.0), "ORDER", self.set.assign == Assign::Order, focus == Row::Deal && self.deal == Assign::Order, 0, Act::Deal(Assign::Order));
        c.button(r(486.0, 72.0, 96.0, 30.0), "BY PITCH", self.set.assign == Assign::Pitch, focus == Row::Deal && self.deal == Assign::Pitch, 0, Act::Deal(Assign::Pitch));
        c.button(r(588.0, 72.0, 110.0, 30.0), "CLEAR ALL", false, focus == Row::ClearAll, 0, Act::ClearPads);

        let n = self.set.slices.len();
        let pages = n.div_ceil(CHIPS).max(1);
        self.chip_page = self.chip_page.min(pages - 1);
        for k in 0..CHIPS {
            let i = self.chip_page * CHIPS + k;
            if i >= n {
                break;
            }
            let (row, col) = (k / 6, k % 6);
            let rect = r(330.0 + col as f32 * 74.0, 110.0 + row as f32 * 38.0, 70.0, 34.0);
            let s = &self.set.slices[i];
            c.button(rect, format!("{} {}", i + 1, s.pitch.map_or(String::new(), note_short)), false, i == self.sel, pitch_rgb(s.pitch), Act::Chip(i));
        }
        if n == 0 {
            c.label(r(330.0, 150.0, 444.0, 20.0), "No slices yet: DETECT in the SLICE view", 0, 1.0);
        }
        c.button(r(330.0, 266.0, 90.0, 28.0), "\u{25C0} PAGE", false, false, 0, Act::ChipPage(-1));
        c.button(r(424.0, 266.0, 90.0, 28.0), "PAGE \u{25B6}", false, false, 0, Act::ChipPage(1));
        c.label(r(520.0, 268.0, 254.0, 24.0), format!("page {}/{}", self.chip_page + 1, pages), 0, 2.0);
        let help = match self.map_mode {
            MapMode::Play => "PLAY: pads play their slice; L1 + pad picks it",
            MapMode::Assign => "ASSIGN: pick a slice, then press a pad to put it there",
            MapMode::Swap => "SWAP: press one pad, then another",
            MapMode::Clear => "CLEAR: press a pad to empty it",
        };
        c.label(r(330.0, 302.0, 444.0, 18.0), help, 1, 0.0);
        let mine = self.set.pads_of(self.sel);
        let txt = if n == 0 { String::new() } else { format!("Slice {} is on {}", self.sel + 1, if mine.is_empty() { "no pad".to_string() } else { format!("pad {}", mine.iter().take(6).map(|p| (p + 1).to_string()).collect::<Vec<_>>().join(", ")) }) };
        c.label(r(330.0, 320.0, 444.0, 16.0), txt, 0, 0.0);
    }

    fn slider_row(&mut self, c: &mut Canvas, y: f32, p: P, label: &str, row: Row, focus: Row) {
        let v = self.p_text(p);
        c.button(r(10.0, y, 34.0, 32.0), "-", false, false, 0, Act::Step(p, -1));
        c.slider(r(46.0, y, 310.0, 32.0), format!("{label}  {v}"), self.p_norm(p), focus == row, Act::Slider(p));
        c.button(r(358.0, y, 34.0, 32.0), "+", false, false, 0, Act::Step(p, 1));
    }

    fn build_tone(&mut self, c: &mut Canvas) {
        let focus = self.row_of();
        let head = match self.selected() {
            Some(s) => format!("SLICE {}   {}   {:.0} ms", self.sel + 1, s.pitch.map_or("unpitched".to_string(), note_name), self.secs(s.len()) * 1000.0),
            None => "No slice selected".to_string(),
        };
        c.label(r(10.0, 30.0, 380.0, 18.0), head, 1, 0.0);
        for (k, (p, label, row)) in [
            (P::Tune, "TUNE", Row::Tune),
            (P::Gain, "GAIN", Row::Gain),
            (P::Attack, "ATTACK", Row::Attack),
            (P::Decay, "DECAY", Row::Decay),
            (P::Sustain, "SUSTAIN", Row::Sustain),
            (P::Release, "RELEASE", Row::Release),
        ]
        .iter()
        .enumerate()
        {
            self.slider_row(c, 52.0 + k as f32 * 36.0, *p, label, *row, focus);
        }
        let m = self.selected().map(|s| (s.tone.mode, s.tone.reverse));
        for (k, mode) in [Mode::OneShot, Mode::Gate, Mode::Loop].iter().enumerate() {
            c.button(r(10.0 + k as f32 * 92.0, 272.0, 88.0, 34.0), mode.name(), m.is_some_and(|m| m.0 == *mode), focus == Row::ToneMode && m.is_some_and(|m| m.0 == *mode), 0, Act::Mode(*mode));
        }
        c.button(r(290.0, 272.0, 100.0, 34.0), "REVERSE", m.is_some_and(|m| m.1), focus == Row::Reverse, 0, Act::Reverse);
        c.button(r(10.0, 312.0, 120.0, 22.0), "PLAY SLICE", false, false, 0, Act::PlaySlice);
        c.button(r(136.0, 312.0, 130.0, 22.0), if self.settings.stereo { "STEREO" } else { "MONO MIX" }, !self.settings.stereo, focus == Row::Stereo, 0, Act::Stereo);

        let choke = self.selected().map_or(0, |s| s.tone.choke);
        c.label(r(410.0, 30.0, 364.0, 18.0), "CHOKE GROUP (slices in a group cut each other)", 0, 0.0);
        c.button(r(410.0, 52.0, 34.0, 32.0), "-", false, false, 0, Act::Choke(-1));
        c.put(0, r(446.0, 52.0, 120.0, 32.0), 1, if choke == 0 { "NONE".to_string() } else { format!("GROUP {choke}") }, 0.0, false, focus == Row::Choke, 0);
        c.button(r(568.0, 52.0, 34.0, 32.0), "+", false, false, 0, Act::Choke(1));
        c.label(r(410.0, 94.0, 364.0, 18.0), "POLYPHONY (voices at once)", 0, 0.0);
        c.button(r(410.0, 116.0, 34.0, 32.0), "-", false, false, 0, Act::Poly(-1));
        c.put(0, r(446.0, 116.0, 120.0, 32.0), 1, format!("{} VOICES", self.settings.poly), 0.0, false, focus == Row::Poly, 0);
        c.button(r(568.0, 116.0, 34.0, 32.0), "+", false, false, 0, Act::Poly(1));
        c.label(r(410.0, 158.0, 364.0, 18.0), "NOTES FROM KEYBOARD / MIDI / OTHER APPS", 0, 0.0);
        for (k, nm) in [NoteMode::Pads, NoteMode::Slices, NoteMode::Tuned].iter().enumerate() {
            c.button(r(410.0 + k as f32 * 100.0, 180.0, 96.0, 32.0), nm.name(), self.settings.note_mode == *nm, focus == Row::Notes && self.settings.note_mode == *nm, 0, Act::Notes(*nm));
        }
        let b = self.settings.base_note;
        c.label(r(410.0, 222.0, 364.0, 18.0), "LOWEST NOTE", 0, 0.0);
        c.button(r(410.0, 244.0, 44.0, 32.0), "-12", false, false, 0, Act::Base(-12));
        c.button(r(456.0, 244.0, 34.0, 32.0), "-", false, false, 0, Act::Base(-1));
        c.put(0, r(492.0, 244.0, 100.0, 32.0), 1, format!("{} ({b})", note_short(b as f32)), 0.0, false, focus == Row::Base, 0);
        c.button(r(594.0, 244.0, 34.0, 32.0), "+", false, false, 0, Act::Base(1));
        c.button(r(630.0, 244.0, 44.0, 32.0), "+12", false, false, 0, Act::Base(12));
        let what = match self.settings.note_mode {
            NoteMode::Pads => "Note n plays pad n minus the lowest note.",
            NoteMode::Slices => "Note n plays slice n minus the lowest note.",
            NoteMode::Tuned => "Any note plays the selected slice at that pitch.",
        };
        c.label(r(410.0, 286.0, 364.0, 18.0), what, 1, 0.0);
        c.label(r(410.0, 306.0, 364.0, 18.0), "Patch Notes in, Trig, V/Oct and Level on the map.", 0, 0.0);
    }

    fn build_file(&mut self, c: &mut Canvas) {
        let focus = self.row_of();
        c.label(r(10.0, 30.0, 420.0, 18.0), format!("LIBRARY  {} clips", self.library.len()), 1, 0.0);
        self.lib_top = self.lib_top.min(self.library.len().saturating_sub(LIB_ROWS));
        if self.lib_sel < self.lib_top {
            self.lib_top = self.lib_sel;
        } else if self.lib_sel >= self.lib_top + LIB_ROWS {
            self.lib_top = self.lib_sel + 1 - LIB_ROWS;
        }
        for k in 0..LIB_ROWS {
            let i = self.lib_top + k;
            let rect = r(10.0, 52.0 + k as f32 * 38.0, 384.0, 34.0);
            match self.library.get(i) {
                Some(p) => {
                    let text = self.lib_label(p);
                    c.button(rect, text, false, i == self.lib_sel, 0, Act::LibRow(k));
                }
                None => c.put(0, rect, 0, "", 0.0, false, false, 0),
            }
        }
        c.button(r(398.0, 52.0, 36.0, 34.0), "\u{25B2}", false, false, 0, Act::LibPage(-1));
        c.button(r(398.0, 90.0, 36.0, 34.0), "\u{25BC}", false, false, 0, Act::LibPage(1));
        if self.library.is_empty() {
            // In the first (empty) slot, not across the border between two.
            c.label(r(10.0, 59.0, 384.0, 20.0), "Put audio in samples/ or on the SD card", 0, 1.0);
        }
        c.label(r(450.0, 30.0, 324.0, 18.0), self.clip_ref.as_ref().map_or("No clip loaded".to_string(), |c| format!("CLIP  {}", c.name)), 1, 0.0);
        c.button(r(450.0, 52.0, 324.0, 34.0), "LOAD SELECTED CLIP", false, focus == Row::ClipSel, 0, Act::LoadClip);
        c.label(r(450.0, 94.0, 324.0, 18.0), "RECORD FROM", 0, 0.0);
        c.button(r(450.0, 114.0, 34.0, 32.0), "\u{25C0}", false, false, 0, Act::Source(-1));
        c.put(0, r(486.0, 114.0, 252.0, 32.0), 1, self.source_name(), 0.0, false, focus == Row::Source, 0);
        c.button(r(740.0, 114.0, 34.0, 32.0), "\u{25B6}", false, false, 0, Act::Source(1));
        let rec = self.recording();
        let secs = self.sh.rec_len.load(Relaxed) as f32 / 48_000.0;
        c.button(r(450.0, 152.0, 324.0, 34.0), if rec { format!("STOP  {secs:.1} s") } else { "RECORD".to_string() }, rec, focus == Row::Record, 0, Act::Rec);
        c.label(r(450.0, 196.0, 324.0, 18.0), format!("SLICE SETS  {}", self.sets.len()), 0, 0.0);
        let top = self.set_sel.saturating_sub(SET_ROWS - 1).min(self.sets.len().saturating_sub(SET_ROWS));
        let top = if self.set_sel < top { self.set_sel } else { top };
        for k in 0..SET_ROWS {
            let i = top + k;
            let rect = r(450.0, 216.0 + k as f32 * 32.0, 324.0, 30.0);
            match self.sets.get(i) {
                Some(p) => {
                    let name = p.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                    c.button(rect, name, false, i == self.set_sel, 0, Act::SetRow(i));
                }
                None => c.put(0, rect, 0, "", 0.0, false, false, 0),
            }
        }
        c.button(r(450.0, 316.0, 158.0, 18.0), "SAVE SET", false, focus == Row::SaveSet, 0, Act::SaveSet);
        c.button(r(616.0, 316.0, 158.0, 18.0), "LOAD SET", false, focus == Row::SetSel, 0, Act::LoadSet);
    }

    // ----- touch ---------------------------------------------------------

    pub(super) fn pointer_event(&mut self, x: f32, y: f32) {
        if x < 0.0 {
            if let Drag::Pad(i) = self.ui.drag {
                self.pad_release(i);
            }
            self.ui.drag = Drag::None;
            return;
        }
        match self.ui.drag {
            Drag::None => self.pointer_down(x, y),
            d => self.pointer_move(d, x, y),
        }
    }

    fn pointer_down(&mut self, x: f32, y: f32) {
        let Some((rect, act)) = self.ui.hot.iter().rev().find(|(r, _)| r.contains(x, y)).copied() else {
            self.ui.drag = Drag::Tap;
            return;
        };
        self.ui.drag = Drag::Tap;
        match act {
            Act::Wave => {
                if self.clip_len() == 0 {
                    return;
                }
                let frame = self.frame_at(x);
                let (_, vl) = self.view_range();
                let tol = (vl as f32 * 12.0 / WAVE.w) as usize;
                if let Some((i, e)) = self.set.nearest_edge(frame, tol) {
                    self.select(i);
                    self.ui.drag = Drag::Edge(i, e);
                } else {
                    self.cursor = frame;
                    if let Some(i) = self.set.slice_at(frame) {
                        self.select(i);
                    }
                    self.push();
                    self.ui.drag = Drag::Cursor;
                }
            }
            Act::Slider(p) => {
                self.p_set_norm(p, (x - rect.x) / rect.w);
                self.ui.drag = Drag::Slider(p, pack(rect));
            }
            Act::Scroll => {
                self.ui.drag = Drag::Scroll(pack(rect));
                self.scroll_to(x, rect);
            }
            Act::Pad(i) => {
                self.pad_press(i, 0.85, false);
                self.ui.drag = Drag::Pad(i);
            }
            a => self.exec(a),
        }
    }

    fn scroll_to(&mut self, x: f32, rect: R) {
        let (_, vl) = self.view_range();
        let span = vl as f32 / self.clip_len().max(1) as f32;
        let t = (x - rect.x) / rect.w;
        if span < 1.0 {
            self.set_scroll((t - span / 2.0) / (1.0 - span));
        }
    }

    fn pointer_move(&mut self, d: Drag, x: f32, y: f32) {
        let _ = y;
        match d {
            Drag::Edge(i, e) => {
                let f = self.frame_at(x);
                self.move_edge(i, e, f);
            }
            Drag::Cursor => {
                self.cursor = self.frame_at(x);
                if let Some(i) = self.set.slice_at(self.cursor) {
                    self.select(i);
                }
                self.push();
            }
            Drag::Slider(p, rp) => {
                let rect = unpack(rp);
                self.p_set_norm(p, (x - rect.x) / rect.w);
            }
            Drag::Scroll(rp) => self.scroll_to(x, unpack(rp)),
            _ => {}
        }
    }

    fn exec(&mut self, a: Act) {
        match a {
            Act::Tab(v) => self.set_view(v),
            Act::Detect => self.detect(),
            Act::Split => self.split_here(),
            Act::Merge => self.merge_next(),
            Act::Delete => self.delete_slice(),
            Act::PlaySlice => self.audition(true),
            Act::PlayClip => self.play_clip(true),
            Act::Zoom(f) => self.set_zoom(self.zoom * f),
            Act::Fit => {
                self.set_zoom(1.0);
                self.set_scroll(0.0);
            }
            Act::Step(p, d) => self.p_step(p, d, false),
            Act::Nudge(e, d) => self.nudge(e, d),
            Act::Mode(m) => self.set_mode(m),
            Act::Reverse => self.toggle_reverse(),
            Act::Choke(d) => self.step_choke(d),
            Act::Poly(d) => self.step_poly(d),
            Act::Notes(m) => self.set_note_mode(m),
            Act::Base(d) => self.step_base(d),
            Act::Stereo => self.toggle_stereo(),
            Act::Bank(k) => self.bank = k.min(self.banks() - 1),
            Act::Map(m) => {
                self.map_mode = m;
                self.swap_from = None;
            }
            Act::Deal(m) => self.deal_now(m),
            Act::ClearPads => {
                self.set.pads = vec![None; PADS];
                self.set.assign = Assign::Manual;
                self.edited_pub();
                self.flash("All pads cleared");
            }
            Act::Chip(i) => self.select(i),
            Act::ChipPage(d) => {
                let pages = self.set.slices.len().div_ceil(CHIPS).max(1) as i32;
                self.chip_page = (self.chip_page as i32 + d).clamp(0, pages - 1) as usize;
            }
            Act::LibRow(k) => {
                let i = self.lib_top + k;
                if i < self.library.len() {
                    if self.lib_sel == i {
                        let p = self.library[i].clone();
                        self.load_path(&p);
                    } else {
                        self.lib_sel = i;
                    }
                }
            }
            Act::LibPage(d) => {
                if !self.library.is_empty() {
                    self.lib_sel = (self.lib_sel as i32 + d * LIB_ROWS as i32).clamp(0, self.library.len() as i32 - 1) as usize;
                }
            }
            Act::LoadClip => self.row_activate_pub(Row::ClipSel),
            Act::SetRow(i) => {
                if self.set_sel == i {
                    self.row_activate_pub(Row::SetSel);
                } else {
                    self.set_sel = i;
                }
            }
            Act::LoadSet => self.row_activate_pub(Row::SetSel),
            Act::SaveSet => self.row_activate_pub(Row::SaveSet),
            Act::Rec => self.toggle_record(),
            Act::Source(d) => self.step_source(d),
            Act::Wave | Act::Scroll | Act::Slider(_) | Act::Pad(_) | Act::None => {}
        }
    }

    pub fn edited_pub(&mut self) {
        self.edited();
    }

    pub fn row_activate_pub(&mut self, r: Row) {
        self.row_activate(r);
    }

    /// Where the middle of a control is, in panel units, for tests that drive real touches.
    pub fn hot_center(&self, a: Act) -> Option<(f32, f32)> {
        self.ui.hot.iter().rev().find(|(_, x)| *x == a).map(|(r, _)| (r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    pub fn ui_rect(&self, a: Act) -> Option<R> {
        self.ui.hot.iter().rev().find(|(_, x)| *x == a).map(|(r, _)| *r)
    }

    pub fn wave_x(&self, frame: usize) -> f32 {
        let (vs, vl) = self.view_range();
        WAVE.x + (frame as f32 - vs as f32) / vl as f32 * WAVE.w
    }

    pub fn wave_y(&self) -> f32 {
        WAVE.y + WAVE.h / 2.0
    }
}

#[allow(dead_code)]
const _: usize = PREVIEW;
