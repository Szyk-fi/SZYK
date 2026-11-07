//! The Studio's screen as data: every view is built as a list of rectangles
//! (what Slint draws) plus a list of hot areas (what a touch or click means).
//! Pads and the D-pad call the same `Ui::act`, so nothing is reachable from
//! only one kind of control. Pointer events arrive as one stream of points in
//! panel units, `(-1, -1)` on release, the way the Chop and Wisp panels do.

use super::ctl::*;
use super::engine::*;
use super::model::*;
use super::persist::Render;
use crate::app::{DawCell, Paint};

pub mod device_page;
pub mod lanes;

pub const VW: f32 = 784.0;
pub const VH: f32 = 360.0;
pub type R = (f32, f32, f32, f32);

pub const NONE: Paint = Paint { k: 0, rgb: 0, a: 0.0 };
pub fn ink(a: f32) -> Paint {
    Paint { k: 1, rgb: 0, a }
}
pub fn acc(a: f32) -> Paint {
    Paint { k: 2, rgb: 0, a }
}
pub fn paper(a: f32) -> Paint {
    Paint { k: 3, rgb: 0, a }
}
pub fn rgb(c: u32, a: f32) -> Paint {
    Paint { k: 4, rgb: c, a }
}
pub const RED: u32 = 0xFF4D4D;
pub const GREEN: u32 = 0x5BE37D;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Session,
    Clip,
    Mixer,
    Arrange,
    File,
}

impl View {
    pub const ALL: [View; 5] = [View::Session, View::Clip, View::Mixer, View::Arrange, View::File];
    pub fn label(self) -> &'static str {
        match self {
            View::Session => "SESSION",
            View::Clip => "CLIP",
            View::Mixer => "MIXER",
            View::Arrange => "ARRANGE",
            View::File => "FILE",
        }
    }
    pub fn step(self, dir: i32) -> View {
        let i = View::ALL.iter().position(|v| *v == self).unwrap_or(0) as i32;
        View::ALL[(i + dir).rem_euclid(View::ALL.len() as i32) as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tgt {
    Vol(u8),
    Pan(u8),
    SendA(u8),
    SendB(u8),
    Master,
    Rev,
    Dly,
    /// Reverb room size.
    RevSize,
    /// Delay time, in sixteenths (0.25 beat steps) up to a whole bar of four beats.
    DlyTime,
    /// Delay feedback.
    DlyFb,
    /// Dial `n` (counted from the first) of the selected clip's instrument, on the DEVICE page.
    Dial(u8),
}

/// The three pages of the CLIP view: the editor, the instrument's dials, and the automation editor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClipPage {
    Edit,
    Device,
    Auto,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum A {
    // transport bar
    Tab(View),
    Play,
    Rec,
    Ovr,
    BpmDn,
    BpmUp,
    Tap,
    Quant,
    Metro,
    CountIn,
    Sig(i8),
    SigUnit,
    /// Swing in percent, 5 at a time.
    Swing(i8),
    /// New project from template 0 (sketch pad), 1 (beat), 2 (house).
    Template(u8),
    RenameProject,
    /// Hide the first-run card.
    Hello,
    /// Punch on/off and its in and out (one beat at a time).
    Punch,
    PunchIn(i8),
    PunchOut(i8),
    /// Bounce every note clip of the selected scene to audio.
    BounceScene,
    Undo,
    Redo,
    StopAll,
    // session
    Slot(u8, u8),
    Scene(u8),
    StopTrack(u8),
    Page(i8, i8),
    Edit,
    NewClip,
    RecordSlot,
    // clip
    Roll,
    ClipLen(i8),
    NoteLen(i8),
    Vel(i8),
    Quantize,
    Double,
    Halve,
    Transpose(i8),
    ClearNotes,
    ClipDup,
    ClipDel,
    ClipGo,
    RollPitch(i8),
    RollBeat(i8),
    Wave,
    Trim(u8),
    Gain(i8),
    Reverse,
    Warp,
    Looping,
    ClipQ(i8),
    AutoRec,
    AutoParam(i8),
    AutoClear,
    /// A page of the CLIP view.
    ClipPage(ClipPage),
    /// The clip's instrument: step through the instruments (the first stop is "follow the track").
    DevStep(i8),
    /// The clip plays its track's instrument again.
    DevFollow,
    /// Select dial `n` (counted from the first) on the DEVICE page.
    DevSel(u8),
    /// Step the selected dial.
    DevDial(i8),
    /// Scroll the dial list.
    DevTop(i8),
    /// Open the automation editor on dial `n`'s lane.
    DialLane(u8),
    /// The breakpoint editor's canvas (a pointer area).
    LaneCanvas,
    /// The velocity lane under the piano roll (a pointer area).
    VelLane,
    LaneSnap(i8),
    LaneZoom(i8),
    LaneScroll(i8),
    /// Cycle the shape after the selected point (or of every segment when none is selected).
    LaneCurve,
    LaneDel,
    LaneAdd,
    /// Fill the lane with `Preset::ALL[n]`; the same preset again doubles its cycles.
    LanePreset(u8),
    /// Bounce the selected note clip to an audio clip.
    Bounce,
    // mixer
    /// STRIPS <-> SENDS: the mixer shows the strips (record, mute, fader) or the sends and pan, each control 36 px tall.
    MixPage,
    Sel(u8),
    Arm(u8),
    Mon(u8),
    Mute(u8),
    Solo(u8),
    Slide(Tgt, bool),
    KindToggle,
    InputStep(i8),
    InstStep(i8),
    Color(i8),
    RecBars(i8),
    /// Open the on-screen keyboard to name the selected track.
    Rename,
    /// A key of the on-screen keyboard (index into `Keyboard::cells`).
    Kb(u8),
    // arrangement
    Lane(u8),
    Ruler,
    ArrRec,
    ArrPlay,
    ArrLoop,
    ArrZoom(i8),
    ArrScroll(i8),
    /// The arrangement shows five tracks at a time (36 px lanes): step the first one.
    ArrTrack(i8),
    ArrSplit,
    ArrDup,
    ArrDel,
    ArrNudge(i8),
    ArrIns,
    ArrHome,
    // file
    FileRow(u8),
    FileScroll(i8),
    FileSave,
    FileSaveNew,
    FileLoad,
    FileNew,
    ExpMix,
    ExpStems,
    ExpClip,
    ExpMidi,
}

#[derive(Clone, Copy, Debug)]
pub struct Hot {
    pub r: R,
    pub a: A,
}

fn inside(r: R, x: f32, y: f32) -> bool {
    x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
}

/// What the pointer is doing between press and release.
#[derive(Clone, Copy, Debug)]
enum G {
    None,
    Slide(Hot),
    Note { key: u8, start: f64, began: bool, moved: bool, was_selected: bool, grab: f64 },
    Wave { end: bool, began: bool },
    Arr { t: usize, i: usize, grab: f64, began: bool, moved: bool },
    Loop { anchor: f64, last: f64 },
    /// Dragging breakpoint `i` of the lane in the editor.
    Pt { i: usize, began: bool, moved: bool, hit: bool, x0: f32, y0: f32 },
    /// Setting the velocity of the note at `start` / `key` from the velocity lane.
    Vel { start: f64, key: u8, began: bool },
    Scrub,
}

/// The views' own state: where each is scrolled and what is selected in it.
pub struct Ui {
    pub view: View,
    /// Session: the 4x4 pad window (track, scene) and the first visible scene row.
    pub win: (usize, usize),
    pub layer: u8,
    pub mix_focus: usize,
    /// Mixer: 0 strips, 1 sends and pan.
    pub mix_page: u8,
    /// Arrangement: the first track shown (`ARR_LANES` at a time).
    pub arr_top: usize,
    /// Piano roll: first visible beat, top pitch row, the pitch the pads write at.
    pub roll_beat: f64,
    pub top_pitch: u8,
    pub cur_pitch: u8,
    pub note_len: f64,
    pub vel: u8,
    pub sel_note: Option<(f64, u8)>,
    /// Arrangement: pixels per beat, first beat shown, the cursor, the selected clip.
    pub arr_ppb: f32,
    pub arr_scroll: f64,
    pub arr_cursor: f64,
    pub arr_sel: Option<(usize, usize)>,
    pub file_sel: usize,
    pub file_top: usize,
    pub projects: Vec<String>,
    pub hot: Vec<Hot>,
    pub stems: Vec<usize>,
    /// The on-screen keyboard (naming a track), while it is open: (keyboard, track).
    pub kb: Option<(crate::keyboard::Keyboard, usize)>,
    /// NEW / LOAD asked while there are unsaved clips: the second tap in a row confirms.
    pending_discard: Option<A>,
    /// The first-run card on an empty SESSION was dismissed.
    pub hello_off: bool,
    /// The automation editor's state (selected point, snap, zoom of each lane).
    pub lane_ed: lanes::LaneEd,
    /// DEVICE page: the first dial shown and the selected dial.
    pub dev_top: usize,
    pub dev_sel: usize,
    g: G,
    down: bool,
    pub frame: u64,
}

/// The delay-time slider's fraction as beats: 16th-note steps from 1/16 to 4 beats.
pub fn delay_beats_from(f: f32) -> f64 {
    0.25 + (f.clamp(0.0, 1.0) as f64 * 15.0).round() * 0.25
}

/// The slider fraction that shows `beats` (the inverse of `delay_beats_from`).
pub fn delay_fraction(beats: f64) -> f32 {
    (((beats - 0.25) / 3.75).clamp(0.0, 1.0)) as f32
}

pub const NOTE_LENS: [f64; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
pub const ARR_ZOOMS: [f32; 5] = [4.0, 8.0, 14.0, 28.0, 56.0];
pub const ROLL_X: f32 = 46.0;
pub const ROLL_Y: f32 = 86.0;
pub const ROLL_W: f32 = 560.0;
pub const ROLL_ROWS: usize = 8;
pub const ROLL_ROW_H: f32 = 20.0;
pub const ROLL_SPAN: f64 = 8.0;
pub const ARR_X: f32 = 104.0;
pub const ARR_W: f32 = 676.0;
pub const ARR_Y: f32 = 76.0;
/// 36 px lanes (the touch minimum), five at a time: `A::ArrTrack` steps through the eight tracks.
pub const LANE_H: f32 = 37.0;
pub const ARR_LANES: usize = 5;
/// Session rows on screen: 36 px cells at a 38 px pitch (`top_scene` is the first).
pub const SESSION_ROWS: usize = 6;
pub const WAVE_X: f32 = 4.0;
pub const WAVE_W: f32 = 600.0;
pub const WAVE_Y: f32 = 86.0;
pub const WAVE_H: f32 = 200.0;

impl Ui {
    pub fn new() -> Ui {
        Ui {
            view: View::Session,
            win: (0, 0),
            layer: 0,
            mix_focus: 0,
            mix_page: 0,
            arr_top: 0,
            roll_beat: 0.0,
            top_pitch: 72,
            cur_pitch: 64,
            note_len: 0.25,
            vel: 100,
            sel_note: None,
            arr_ppb: 14.0,
            arr_scroll: 0.0,
            arr_cursor: 0.0,
            arr_sel: None,
            file_sel: 0,
            file_top: 0,
            projects: Vec::new(),
            hot: Vec::new(),
            stems: Vec::new(),
            kb: None,
            pending_discard: None,
            hello_off: false,
            lane_ed: lanes::LaneEd::default(),
            dev_top: 0,
            dev_sel: 0,
            g: G::None,
            down: false,
            frame: 0,
        }
    }

    /// The first session row on screen (the pad window always shows).
    pub fn top_scene(&self) -> usize {
        (self.win.1 / 4 * 4).min(SCENES - SESSION_ROWS)
    }

    pub fn set_view(&mut self, st: &mut Studio, v: View) {
        self.view = v;
        self.g = G::None;
        self.kb = None;
        self.layer = 0;
        self.lane_ed.reset();
        match v {
            View::Clip => self.focus_clip(st),
            View::File => self.projects = st.project_list(),
            _ => {}
        }
        let _ = st;
    }

    /// Frames the roll on the selected clip's notes.
    pub fn focus_clip(&mut self, st: &Studio) {
        self.roll_beat = 0.0;
        self.sel_note = None;
        if let Some(m) = st.p.clip(st.sel.0, st.sel.1).and_then(|c| c.as_midi()) {
            if let Some(lo) = m.notes.iter().map(|n| n.key).min() {
                let hi = m.notes.iter().map(|n| n.key).max().unwrap_or(lo);
                let mid = (lo as u32 + hi as u32) / 2;
                self.top_pitch = (mid as u8 + 5).clamp(14, 127);
                self.cur_pitch = mid as u8;
            }
        }
    }

    pub fn follow_selection(&mut self, st: &Studio) {
        self.win = (st.sel.0 / 4 * 4, st.sel.1 / 4 * 4);
        self.keep_track_in_view(st.sel.0);
    }

    /// The arrangement's first track, moved just far enough that `track` shows.
    pub fn keep_track_in_view(&mut self, track: usize) {
        if track < self.arr_top {
            self.arr_top = track;
        } else if track >= self.arr_top + ARR_LANES {
            self.arr_top = track + 1 - ARR_LANES;
        }
        self.arr_top = self.arr_top.min(TRACKS - ARR_LANES);
    }

    // -------------------------------------------------------------- pointer

    pub fn pointer(&mut self, st: &mut Studio, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            if self.down {
                self.release(st);
            }
            self.down = false;
            return;
        }
        if !self.down {
            self.down = true;
            self.press(st, x, y);
        } else {
            self.drag(st, x, y);
        }
    }

    /// The page of the CLIP view the pad layer shows. A note clip has four layers (STEPS, PLAY, DEVICE, AUTO), an
    /// audio clip two (EDIT, AUTO).
    pub fn clip_page(&self, midi: bool) -> ClipPage {
        let n = if midi { 5 } else { 2 };
        match (midi, self.layer as usize % n) {
            (true, 2) => ClipPage::Device,
            (true, 3) | (false, 1) => ClipPage::Auto,
            _ => ClipPage::Edit,
        }
    }

    fn set_clip_page(&mut self, st: &mut Studio, p: ClipPage) {
        let midi = st.p.clip(st.sel.0, st.sel.1).is_some_and(|c| c.is_midi());
        self.layer = match (p, midi) {
            (ClipPage::Edit, _) => 0,
            (ClipPage::Device, true) => 2,
            (ClipPage::Device, false) => {
                st.status = "An audio clip has no instrument".into();
                self.layer
            }
            (ClipPage::Auto, true) => 3,
            (ClipPage::Auto, false) => 1,
        };
        self.g = G::None;
    }

    pub fn is_down(&self) -> bool {
        self.down
    }

    fn press(&mut self, st: &mut Studio, x: f32, y: f32) {
        self.g = G::None;
        let Some(h) = self.hot.iter().rev().find(|h| inside(h.r, x, y)).copied() else { return };
        match h.a {
            A::Slide(..) => {
                self.g = G::Slide(h);
                self.slide(st, h, x, y, true);
            }
            A::Roll => self.roll_press(st, h.r, x, y),
            A::Wave => self.wave_press(st, h.r, x),
            A::Lane(t) => self.lane_press(st, h.r, t as usize, x),
            A::LaneCanvas => self.edit_press(st, h.r, x, y),
            A::VelLane => self.vel_press(st, h.r, x, y),
            A::Ruler => {
                let b = self.arr_beat(h.r, x);
                self.arr_cursor = b;
                self.g = G::Loop { anchor: b, last: b };
            }
            a => self.act(st, a),
        }
    }

    fn drag(&mut self, st: &mut Studio, x: f32, y: f32) {
        match self.g {
            G::Slide(h) => self.slide(st, h, x, y, false),
            G::Note { .. } => self.note_drag(st, x, y),
            G::Wave { .. } => self.wave_drag(st, x),
            G::Arr { .. } => self.arr_drag(st, x),
            G::Pt { .. } => self.lane_drag(st, x, y),
            G::Vel { .. } => self.vel_drag(st, y),
            G::Loop { anchor, .. } => {
                let r = self.hot.iter().find(|h| h.a == A::Ruler).map(|h| h.r).unwrap_or((ARR_X, 38.0, ARR_W, 36.0));
                let b = self.arr_beat(r, x);
                self.g = G::Loop { anchor, last: b };
            }
            _ => {}
        }
    }

    fn release(&mut self, st: &mut Studio) {
        match self.g {
            G::Note { began, moved, was_selected, key, start, .. } => {
                if began {
                    st.end_edit(moved);
                }
                if !moved && !began {
                    // A plain tap on a selected note takes it away.
                    if was_selected {
                        let (t, s) = st.sel;
                        st.edit_clip(t, s, |c| match c.as_midi_mut() {
                            Some(m) => m.note_at(start, key).map(|i| m.notes.remove(i)).is_some(),
                            None => false,
                        });
                        self.sel_note = None;
                    }
                }
            }
            G::Wave { began, .. } => st.end_edit(began),
            G::Pt { .. } => self.lane_release(st),
            G::Vel { began, .. } => st.end_edit(began),
            G::Arr { began, moved, .. } => st.end_edit(began && moved),
            G::Loop { anchor, last } => {
                let bar = st.p.bar();
                let (a, b) = (anchor.min(last), anchor.max(last));
                if b - a >= bar * 0.5 {
                    let a = (a / bar).floor() * bar;
                    let b = ((b / bar).ceil() * bar).max(a + bar);
                    st.set_loop_region(a, b);
                    if !st.p.loop_on {
                        st.toggle_loop();
                    }
                }
            }
            _ => {}
        }
        self.g = G::None;
    }

    fn slide(&mut self, st: &mut Studio, h: Hot, x: f32, y: f32, first: bool) {
        let A::Slide(tgt, horiz) = h.a else { return };
        let f = if horiz { (x - h.r.0) / h.r.2 } else { 1.0 - (y - h.r.1) / h.r.3 }.clamp(0.0, 1.0);
        if first {
            // Moving a fader while recording automation is the point; otherwise one undo step per move would be noise.
        }
        match tgt {
            Tgt::Vol(t) => st.set_vol(t as usize, f * 1.25),
            Tgt::Pan(t) => st.set_pan(t as usize, if (f - 0.5).abs() < 0.03 { 0.0 } else { f * 2.0 - 1.0 }),
            Tgt::SendA(t) => st.set_send(t as usize, 0, f),
            Tgt::SendB(t) => st.set_send(t as usize, 1, f),
            Tgt::Master => st.set_master(f * 1.25),
            Tgt::Rev => {
                st.p.reverb_level = f;
                st.dirty = true;
                st.sync_globals();
            }
            Tgt::Dly => {
                st.p.delay_level = f;
                st.dirty = true;
                st.sync_globals();
            }
            Tgt::RevSize => {
                st.p.reverb_size = f;
                st.dirty = true;
                st.sync_globals();
            }
            Tgt::DlyTime => {
                st.p.delay_beats = delay_beats_from(f);
                st.dirty = true;
                st.sync_globals();
            }
            Tgt::Dial(n) => self.dial_slide(st, n as usize, f),
            Tgt::DlyFb => {
                // The delay stops feeding itself at 0.95 (fx::Delay), so the slider ends there.
                st.p.delay_fb = f * 0.95;
                st.dirty = true;
                st.sync_globals();
            }
        }
    }

    // ---------------------------------------------------------------- roll

    fn roll_cell(&self, r: R, x: f32, y: f32) -> (f64, u8) {
        let ppb = r.2 as f64 / ROLL_SPAN;
        let beat = self.roll_beat + ((x - r.0) as f64 / ppb);
        let row = ((y - r.1) / ROLL_ROW_H).floor().max(0.0) as i32;
        let pitch = (self.top_pitch as i32 - row).clamp(0, 127) as u8;
        (beat, pitch)
    }

    fn roll_press(&mut self, st: &mut Studio, r: R, x: f32, y: f32) {
        let (t, s) = st.sel;
        let (beat, pitch) = self.roll_cell(r, x, y);
        let Some(m) = st.p.clip(t, s).and_then(|c| c.as_midi()) else { return };
        if beat >= m.len || beat < 0.0 {
            return;
        }
        self.cur_pitch = pitch;
        let hit = m.notes.iter().find(|n| n.key == pitch && beat >= n.start - 1e-9 && beat < n.start + n.len.max(0.25)).copied();
        match hit {
            Some(n) => {
                let was = self.sel_note == Some((n.start, n.key));
                self.sel_note = Some((n.start, n.key));
                self.vel = n.vel;
                self.g = G::Note { key: n.key, start: n.start, began: false, moved: false, was_selected: was, grab: beat - n.start };
            }
            None => {
                let start = (beat / 0.25).floor() * 0.25;
                let len = self.note_len.min(m.len - start);
                let vel = self.vel;
                if st.edit_clip(t, s, |c| c.as_midi_mut().is_some_and(|m| m.toggle(start, pitch, len, vel))) {
                    self.sel_note = Some((start, pitch));
                    self.g = G::Note { key: pitch, start, began: false, moved: false, was_selected: false, grab: beat - start };
                } else {
                    st.status = "That clip holds no more notes".into();
                }
            }
        }
    }

    fn note_drag(&mut self, st: &mut Studio, x: f32, y: f32) {
        let G::Note { key, start, began, was_selected, grab, .. } = self.g else { return };
        let r = self.hot.iter().find(|h| h.a == A::Roll).map(|h| h.r).unwrap_or((ROLL_X, ROLL_Y, ROLL_W, ROLL_ROW_H * ROLL_ROWS as f32));
        let (beat, pitch) = self.roll_cell(r, x, y);
        let new_start = (((beat - grab) / 0.25).round() * 0.25).max(0.0);
        if new_start == start && pitch == key {
            return;
        }
        let (t, s) = st.sel;
        if !began {
            st.begin_edit();
        }
        let mut done = None;
        if let Some(m) = st.p.clip_mut(t, s).and_then(|c| c.as_midi_mut()) {
            if let Some(i) = m.note_at(start, key) {
                let mut n = m.notes[i];
                n.start = new_start.min((m.len - n.len.min(m.len)).max(0.0));
                n.key = pitch;
                if m.note_at(n.start, n.key).is_none() || (n.start == start && n.key == key) {
                    m.notes.remove(i);
                    m.notes.push(n);
                    m.sort();
                    done = Some((n.start, n.key));
                }
            }
        }
        if let Some((ns, nk)) = done {
            st.sync_slot(t, s);
            self.sel_note = Some((ns, nk));
            self.g = G::Note { key: nk, start: ns, began: true, moved: true, was_selected, grab };
        } else if !began {
            st.end_edit(false);
        }
    }

    // ---------------------------------------------------------------- wave

    fn wave_press(&mut self, st: &mut Studio, r: R, x: f32) {
        let (t, s) = st.sel;
        let Some(a) = st.p.clip(t, s).and_then(|c| c.as_audio()) else { return };
        let total = a.data_beats().max(0.25);
        let px = |b: f64| r.0 + (b / total) as f32 * r.2;
        let end = (x - px(a.end_b)).abs() < (x - px(a.start_b)).abs();
        self.g = G::Wave { end, began: false };
        self.wave_drag(st, x);
    }

    fn wave_drag(&mut self, st: &mut Studio, x: f32) {
        let G::Wave { end, began } = self.g else { return };
        let (t, s) = st.sel;
        let r = self.hot.iter().find(|h| h.a == A::Wave).map(|h| h.r).unwrap_or((WAVE_X, WAVE_Y, WAVE_W, WAVE_H));
        let Some(a) = st.p.clip(t, s).and_then(|c| c.as_audio()) else { return };
        let total = a.data_beats().max(0.25);
        let b = ((((x - r.0) / r.2).clamp(0.0, 1.0) as f64 * total) / 0.25).round() * 0.25;
        let (cs, ce) = (a.start_b, a.end_b);
        let (ns, ne) = if end { (cs, b.max(cs + 0.25).min(total)) } else { (b.min(ce - 0.25).max(0.0), ce) };
        if ns == cs && ne == ce {
            return;
        }
        if !began {
            st.begin_edit();
        }
        if let Some(a) = st.p.clip_mut(t, s).and_then(|c| c.as_audio_mut()) {
            a.start_b = ns;
            a.end_b = ne;
        }
        st.sync_slot(t, s);
        self.g = G::Wave { end, began: true };
    }

    // ----------------------------------------------------------------- arr

    pub fn arr_beat(&self, r: R, x: f32) -> f64 {
        (self.arr_scroll + ((x - r.0) / self.arr_ppb) as f64).max(0.0)
    }

    fn lane_press(&mut self, st: &mut Studio, r: R, t: usize, x: f32) {
        let beat = self.arr_beat(r, x);
        st.sel.0 = t;
        match st.p.arr_at(t, beat) {
            Some(i) => {
                self.arr_sel = Some((t, i));
                let start = st.p.tracks[t].arr[i].start;
                self.arr_cursor = beat;
                self.g = G::Arr { t, i, grab: beat - start, began: false, moved: false };
            }
            None => {
                self.arr_sel = None;
                self.arr_cursor = beat;
                self.g = G::Scrub;
            }
        }
    }

    fn arr_drag(&mut self, st: &mut Studio, x: f32) {
        let G::Arr { t, i, grab, began, moved } = self.g else { return };
        let r = self.hot.iter().find(|h| h.a == A::Lane(t as u8)).map(|h| h.r).unwrap_or((ARR_X, ARR_Y, ARR_W, LANE_H));
        let beat = self.arr_beat(r, x);
        let q = st.p.bar().max(1.0);
        let want = (((beat - grab) / q).round() * q).max(0.0);
        let Some(cur) = st.p.tracks[t].arr.get(i).map(|c| c.start) else { return };
        if (want - cur).abs() < 1e-9 {
            return;
        }
        if !began {
            st.begin_edit();
        }
        let mut ni = None;
        let mut tmp = std::mem::replace(&mut st.p, Project::default());
        ni = tmp.arr_move(t, i, want).or(ni);
        st.p = tmp;
        st.sync_arr(t);
        let ni = ni.unwrap_or(i);
        self.arr_sel = Some((t, ni));
        self.g = G::Arr { t, i: ni, grab, began: true, moved: moved || ni != i || want != cur };
    }

    // --------------------------------------------------------------- tick

    /// Once a frame: stems queued one after another, the project list refreshed.
    pub fn tick(&mut self, st: &mut Studio) {
        self.frame = self.frame.wrapping_add(1);
        if st.export.is_none() && !self.stems.is_empty() {
            let t = self.stems.remove(0);
            st.export_audio(Render::Stem(t));
        }
    }

    // ----------------------------------------------------------------- act

    /// Every discrete action; pads, the D-pad and touch all end up here.
    pub fn act(&mut self, st: &mut Studio, a: A) {
        let (t, s) = st.sel;
        let asked = self.pending_discard.take();
        if matches!(a, A::FileNew | A::FileLoad | A::Template(_)) && st.dirty && st.p.tracks.iter().any(|t| t.has_clips()) && asked != Some(a) {
            self.pending_discard = Some(a);
            st.status = "Unsaved changes. Tap again to discard them, or SAVE first".into();
            return;
        }
        match a {
            A::Tab(v) => self.set_view(st, v),
            A::Play => st.toggle_play(),
            A::Rec => {
                let on = !st.arr_rec;
                st.set_arr_record(on);
            }
            A::Ovr => st.overdub_playing(),
            A::BpmDn => st.set_bpm(st.p.bpm - 1.0),
            A::BpmUp => st.set_bpm(st.p.bpm + 1.0),
            A::Tap => st.tap_tempo(),
            A::Quant => st.step_quant(1),
            A::Metro => st.toggle_metronome(),
            A::CountIn => st.toggle_count_in(),
            A::Sig(d) => st.set_beats_per_bar((st.p.beats_per_bar as i32 + d as i32).clamp(2, 12) as u8),
            A::SigUnit => st.toggle_beat_unit(),
            A::Swing(d) => st.set_swing(st.p.swing as i32 + d as i32 * 5),
            A::Template(k) => {
                st.new_from_template(k);
                self.view = View::Session;
                self.win = (0, 0);
                self.follow_selection(st);
            }
            A::RenameProject => {
                let name = st.p.name.clone();
                self.kb = Some((crate::keyboard::Keyboard::new("NAME PROJECT", &name, 16), usize::MAX));
            }
            A::Hello => self.hello_off = true,
            A::Punch => st.toggle_punch(),
            A::PunchIn(d) => st.step_punch(0, d as i32),
            A::PunchOut(d) => st.step_punch(1, d as i32),
            A::BounceScene => {
                st.bounce_scene(s);
            }
            A::Undo => {
                st.undo();
            }
            A::Redo => {
                st.redo();
            }
            A::StopAll => st.stop_all(),
            A::Slot(t, s) => {
                st.sel = (t as usize, s as usize);
                self.follow_selection(st);
                st.tap_slot(t as usize, s as usize);
            }
            A::Scene(s) => {
                st.sel.1 = s as usize;
                self.follow_selection(st);
                st.launch_scene(s as usize);
            }
            A::StopTrack(t) => st.stop_track(t as usize),
            A::Page(dt, ds) => {
                let nt = (st.sel.0 as i32 + dt as i32 * 4).clamp(0, TRACKS as i32 - 1) as usize;
                let ns = (st.sel.1 as i32 + ds as i32 * 4).clamp(0, SCENES as i32 - 1) as usize;
                st.sel = (nt, ns);
                self.follow_selection(st);
            }
            A::Edit => {
                if st.p.clip(t, s).is_some() {
                    self.set_view(st, View::Clip);
                } else {
                    st.status = "Nothing here to edit. Record a clip or make a new note clip".into();
                }
            }
            A::NewClip => {
                if st.new_clip(t, s) {
                    self.set_view(st, View::Clip);
                }
            }
            A::RecordSlot => {
                if st.state(t, s) == EMPTY || matches!(st.state(t, s), RECORDING | REC_QUEUED) {
                    st.tap_slot(t, s);
                } else {
                    st.overdub_playing();
                }
            }
            A::ClipLen(d) => self.clip_len(st, d as i32),
            A::NoteLen(d) => {
                let i = NOTE_LENS.iter().position(|v| *v == self.note_len).unwrap_or(0) as i32;
                self.note_len = NOTE_LENS[(i + d as i32).clamp(0, 4) as usize];
                if let Some((start, key)) = self.sel_note {
                    let len = self.note_len;
                    st.edit_clip(t, s, |c| match c.as_midi_mut() {
                        Some(m) => m.note_at(start, key).map(|i| m.notes[i].len = len.min(m.len - start)).is_some(),
                        None => false,
                    });
                }
            }
            A::Vel(d) => {
                self.vel = (self.vel as i32 + d as i32 * 8).clamp(1, 127) as u8;
                if let Some((start, key)) = self.sel_note {
                    let v = self.vel;
                    st.edit_clip(t, s, |c| match c.as_midi_mut() {
                        Some(m) => m.note_at(start, key).map(|i| m.notes[i].vel = v).is_some(),
                        None => false,
                    });
                }
            }
            A::Quantize => {
                if st.edit_clip(t, s, |c| match c.as_midi_mut() {
                    Some(m) if !m.notes.is_empty() => {
                        m.quantize(0.25, 1.0);
                        true
                    }
                    _ => false,
                }) {
                    st.status = "Notes snapped to 16ths".into();
                }
                self.sel_note = None;
            }
            A::Double => {
                // 16 bars is the longest clip (`MidiClip::double` alone allows twice that in 4/4).
                let longest = MAX_CLIP_BARS as f64 * st.p.bar();
                if !st.edit_clip(t, s, |c| c.as_midi_mut().is_some_and(|m| m.len * 2.0 <= longest + 1e-9 && m.double())) {
                    st.status = "Doubling needs room (16 bars at most)".into();
                }
            }
            A::Halve => {
                st.edit_clip(t, s, |c| match c.as_midi_mut() {
                    Some(m) if m.len > 1.0 => {
                        m.halve();
                        true
                    }
                    _ => false,
                });
                self.sel_note = None;
            }
            A::Transpose(d) => {
                st.edit_clip(t, s, |c| match c.as_midi_mut() {
                    Some(m) if !m.notes.is_empty() => {
                        m.transpose(d as i32);
                        true
                    }
                    _ => false,
                });
                self.sel_note = None;
            }
            A::ClearNotes => {
                st.clear_clip_notes(t, s);
                self.sel_note = None;
            }
            A::ClipDup => {
                st.duplicate_clip(t, s);
            }
            A::ClipDel => {
                st.delete_clip(t, s);
                self.set_view(st, View::Session);
            }
            A::ClipGo => st.tap_slot(t, s),
            A::RollPitch(d) => {
                self.top_pitch = (self.top_pitch as i32 + d as i32 * 3).clamp(ROLL_ROWS as i32, 127) as u8;
                self.cur_pitch = self.cur_pitch.clamp(self.top_pitch.saturating_sub(ROLL_ROWS as u8 - 1), self.top_pitch);
            }
            A::RollBeat(d) => {
                let len = st.p.clip(t, s).map(|c| c.len_beats()).unwrap_or(4.0);
                self.roll_beat = (self.roll_beat + d as f64 * 4.0).clamp(0.0, (len - 4.0).max(0.0));
            }
            A::Trim(w) => {
                let (dx, end) = match w {
                    0 => (-0.25, false),
                    1 => (0.25, false),
                    2 => (-0.25, true),
                    _ => (0.25, true),
                };
                st.edit_clip(t, s, |c| match c.as_audio_mut() {
                    Some(a) => {
                        let total = a.data_beats();
                        // No sound (a missing file loads as silence) or less than a step of it: nothing to trim.
                        // `clamp` panics when its bounds cross.
                        if total < 0.25 {
                            return false;
                        }
                        if end {
                            let e = (a.end_b + dx).clamp((a.start_b + 0.25).min(total), total);
                            let ch = e != a.end_b;
                            a.end_b = e;
                            ch
                        } else {
                            let b = (a.start_b + dx).clamp(0.0, (a.end_b - 0.25).max(0.0));
                            let ch = b != a.start_b;
                            a.start_b = b;
                            ch
                        }
                    }
                    None => false,
                });
            }
            A::Gain(d) => {
                st.edit_clip(t, s, |c| match c.as_audio_mut() {
                    Some(a) => {
                        let g = (a.gain * 10f32.powf(d as f32 / 20.0)).clamp(0.1, 4.0);
                        let ch = g != a.gain;
                        a.gain = g;
                        ch
                    }
                    None => false,
                });
            }
            A::Reverse => {
                st.edit_clip(t, s, |c| c.as_audio_mut().map(|a| a.reverse = !a.reverse).is_some());
            }
            A::Warp => {
                st.edit_clip(t, s, |c| c.as_audio_mut().map(|a| a.warp = !a.warp).is_some());
            }
            A::Looping => {
                st.edit_clip(t, s, |c| {
                    c.looping = !c.looping;
                    true
                });
            }
            A::ClipQ(d) => {
                st.edit_clip(t, s, |c| {
                    let mut opts: Vec<Option<Quant>> = vec![None];
                    opts.extend(Quant::ALL.iter().map(|q| Some(*q)));
                    let i = opts.iter().position(|o| *o == c.quant).unwrap_or(0) as i32;
                    c.quant = opts[(i + d as i32).rem_euclid(opts.len() as i32) as usize];
                    true
                });
            }
            A::AutoRec => st.toggle_auto_rec(),
            A::AutoParam(d) => self.lane_pick(st, d as i32),
            A::AutoClear => {
                let id = st.auto_id.clone();
                if st.clear_lane(t, s, &id) {
                    self.lane_ed.sel = None;
                } else {
                    st.status = "That clip has no lane for this control".into();
                }
            }
            A::ClipPage(p) => self.set_clip_page(st, p),
            A::DevStep(d) => {
                st.step_clip_device(t, s, d as i32);
                self.dev_top = 0;
                self.dev_sel = 0;
            }
            A::DevFollow => {
                st.set_clip_device(t, s, None);
                self.dev_top = 0;
                self.dev_sel = 0;
            }
            A::DevSel(n) => self.dev_select(st, n as usize),
            A::DevDial(d) => self.dev_dial(st, d as i32),
            A::DevTop(d) => self.dev_scroll(st, d as i32),
            A::DialLane(n) => self.dial_lane(st, n as usize),
            A::LaneSnap(d) => self.lane_snap(d as i32),
            A::LaneZoom(d) => self.lane_zoom(st, d as i32),
            A::LaneScroll(d) => self.lane_scroll(st, d as i32),
            A::LaneCurve => self.lane_curve(st),
            A::LaneDel => self.lane_delete(st),
            A::LaneAdd => self.lane_add(st),
            A::LanePreset(n) => self.lane_preset_pick(st, n as usize),
            A::Sel(t) => {
                st.sel.0 = t as usize;
                self.follow_selection(st);
            }
            A::MixPage => self.mix_page = 1 - self.mix_page.min(1),
            A::ArrTrack(d) => {
                self.arr_top = (self.arr_top as i32 + d as i32).clamp(0, (TRACKS - ARR_LANES) as i32) as usize;
                // The selected track stays on screen: it moves with the page.
                st.sel.0 = st.sel.0.clamp(self.arr_top, self.arr_top + ARR_LANES - 1);
            }
            A::Arm(t) => st.toggle_arm(t as usize),
            A::Mon(t) => st.toggle_monitor(t as usize),
            A::Mute(t) => st.toggle_mute(t as usize),
            A::Solo(t) => st.toggle_solo(t as usize),
            A::KindToggle => {
                let k = if st.p.tracks[t].kind == TrackKind::Midi { TrackKind::Audio } else { TrackKind::Midi };
                st.set_kind(t, k);
            }
            A::InputStep(d) => {
                if st.p.tracks[t].kind == TrackKind::Audio {
                    st.step_input(t, d as i32);
                } else {
                    st.step_rec_from(t, d as i32);
                }
            }
            A::InstStep(d) => st.step_instrument(t, d as i32),
            A::Color(d) => {
                st.commit(|p| p.tracks[t].color = (p.tracks[t].color as i32 + d as i32).rem_euclid(8) as u8);
            }
            A::RecBars(d) => st.step_rec_bars(d as i32),
            A::Bounce => {
                st.bounce_note_clip(t, s);
            }
            A::Rename => {
                let name = st.p.tracks[t].name.clone();
                self.kb = Some((crate::keyboard::Keyboard::new(&format!("NAME TRACK {}", t + 1), &name, 12), t));
            }
            A::Kb(i) => {
                if let Some((k, tr)) = self.kb.as_mut() {
                    let tr = *tr;
                    match k.tap(i as usize) {
                        crate::keyboard::Outcome::Typing => {}
                        crate::keyboard::Outcome::Submit(n) => {
                            self.kb = None;
                            if tr == usize::MAX {
                                st.rename_project(&n);
                            } else {
                                st.rename_track(tr, &n);
                            }
                        }
                        crate::keyboard::Outcome::Cancel => self.kb = None,
                    }
                }
            }
            A::ArrRec => {
                let on = !st.arr_rec;
                st.set_arr_record(on);
            }
            A::ArrPlay => st.arr_play(),
            A::ArrLoop => st.toggle_loop(),
            A::ArrZoom(d) => {
                let i = ARR_ZOOMS.iter().position(|z| *z == self.arr_ppb).unwrap_or(2) as i32;
                self.arr_ppb = ARR_ZOOMS[(i + d as i32).clamp(0, 4) as usize];
            }
            A::ArrScroll(d) => {
                let span = (ARR_W / self.arr_ppb) as f64;
                self.arr_scroll = (self.arr_scroll + d as f64 * span * 0.5).max(0.0);
            }
            A::ArrSplit => {
                if let Some((t, i)) = self.arr_sel {
                    let beat = self.arr_cursor;
                    if !st.arr_edit(t, |p| p.arr_split(t, i, beat)) {
                        st.status = "Put the cursor inside the clip to split it".into();
                    }
                } else {
                    st.status = "Tap a clip on the arrangement first".into();
                }
            }
            A::ArrDup => {
                if let Some((t, i)) = self.arr_sel {
                    st.arr_edit(t, |p| p.arr_duplicate(t, i));
                }
            }
            A::ArrDel => {
                if let Some((t, i)) = self.arr_sel.take() {
                    st.arr_edit(t, |p| p.arr_delete(t, i));
                }
            }
            A::ArrNudge(d) => {
                if let Some((t, i)) = self.arr_sel {
                    let bar = st.p.bar();
                    let Some(cur) = st.p.tracks[t].arr.get(i).map(|c| c.start) else { return };
                    let want = (cur + d as f64 * bar).max(0.0);
                    let mut ni = None;
                    st.arr_edit(t, |p| {
                        ni = p.arr_move(t, i, want);
                        ni.is_some()
                    });
                    if let Some(ni) = ni {
                        self.arr_sel = Some((t, ni));
                    }
                }
            }
            A::ArrIns => {
                let bar = st.p.bar();
                let bars = st.p.clip(t, s).map(|c| (c.len_beats() / bar).ceil().max(1.0) as u32).unwrap_or(1);
                st.arr_insert(t, s, self.arr_cursor, bars);
            }
            A::ArrHome => {
                self.arr_cursor = 0.0;
                self.arr_scroll = 0.0;
            }
            A::FileRow(i) => self.file_sel = (self.file_top + i as usize).min(self.projects.len().saturating_sub(1)),
            A::FileScroll(d) => {
                self.file_top = (self.file_top as i32 + d as i32).clamp(0, self.projects.len().saturating_sub(7) as i32) as usize;
            }
            A::FileSave => {
                st.save_project();
                self.projects = st.project_list();
            }
            A::FileSaveNew => {
                st.save_as_new();
                self.projects = st.project_list();
            }
            A::FileLoad => {
                if let Some(n) = self.projects.get(self.file_sel).cloned() {
                    if st.load_project(&n) {
                        self.view = View::Session;
                        self.follow_selection(st);
                    }
                } else {
                    st.status = "No saved projects yet".into();
                }
            }
            A::FileNew => {
                st.new_project();
                self.view = View::Session;
                self.win = (0, 0);
            }
            A::ExpMix => st.export_audio(Render::Mixdown),
            A::ExpStems => {
                self.stems = (0..TRACKS).filter(|t| st.p.tracks[*t].kind == TrackKind::Audio && !st.p.tracks[*t].arr.is_empty()).collect();
                if self.stems.is_empty() {
                    st.status = "No audio track has anything on the arrangement to export".into();
                }
            }
            A::ExpClip => st.export_audio(Render::Clip(t, s)),
            A::ExpMidi => {
                st.export_midi(t, s);
            }
            // Continuous areas are handled by the pointer.
            A::Roll | A::Wave | A::Lane(_) | A::Ruler | A::LaneCanvas | A::VelLane | A::Slide(..) => {}
        }
    }

    /// Hardware input while the name keyboard is open: the D-pad moves the key, SELECT
    /// types it, `cancel` (L1 + SELECT) closes it.
    pub fn kb_input(&mut self, st: &mut Studio, dx: i32, dy: i32, press: bool, cancel: bool) {
        let Some((k, _)) = self.kb.as_mut() else { return };
        if cancel {
            self.kb = None;
            return;
        }
        k.nav(dx, dy);
        if press {
            let i = k.focused_index();
            self.act(st, A::Kb(i as u8));
        }
    }

    fn clip_len(&mut self, st: &mut Studio, d: i32) {
        let (t, s) = st.sel;
        let bar = st.p.bar();
        st.edit_clip(t, s, |c| {
            if let Some(m) = c.as_midi_mut() {
                let bars = ((m.len / bar).round() as i32 + d).clamp(1, MAX_CLIP_BARS as i32) as f64;
                let nl = bars * bar;
                let ch = nl != m.len;
                m.len = nl;
                m.notes.retain(|n| n.start < nl);
                for n in m.notes.iter_mut() {
                    n.len = n.len.min(nl - n.start);
                }
                ch
            } else if let Some(a) = c.as_audio_mut() {
                let bars = ((a.len_beats() / bar).round() as i32 + d).clamp(1, MAX_CLIP_BARS as i32) as f64;
                let e = (a.start_b + bars * bar).min(a.data_beats());
                let ch = e != a.end_b;
                a.end_b = e;
                ch
            } else {
                false
            }
        });
    }
}

// ------------------------------------------------------------------ builder

/// Collects the cells and hot areas of one frame.
pub struct B {
    pub cells: Vec<DawCell>,
    pub hot: Vec<Hot>,
}

impl B {
    pub fn new() -> B {
        B { cells: Vec::with_capacity(400), hot: Vec::with_capacity(120) }
    }

    pub fn rect(&mut self, r: R, fill: Paint, line: Paint, radius: f32) {
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, radius, ..Default::default() });
    }

    pub fn text(&mut self, r: R, s: &str, size: f32, color: Paint, align: u8) {
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, text: s.to_string(), ink: color, size, align, ..Default::default() });
    }

    pub fn boxed(&mut self, r: R, fill: Paint, line: Paint, s: &str, size: f32, color: Paint, align: u8, radius: f32) {
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: s.to_string(), ink: color, size, align, radius });
    }

    pub fn hot(&mut self, r: R, a: A) {
        self.hot.push(Hot { r, a });
    }

    /// A button: lit when `on`, dimmed when `off`.
    pub fn button(&mut self, r: R, label: &str, on: bool, a: A) {
        let (fill, line, c) = if on { (acc(1.0), acc(1.0), paper(1.0)) } else { (ink(0.07), ink(0.28), ink(0.95)) };
        let size = if label.chars().count() <= 6 || r.2 > 100.0 { 12.0 } else { 10.0 };
        self.boxed(r, fill, line, label, size, c, 1, 5.0);
        self.hot(r, a);
    }

    /// A button in a colour of its own (the record button's red).
    pub fn button_rgb(&mut self, r: R, label: &str, color: u32, on: bool, a: A) {
        let (fill, c) = if on { (rgb(color, 0.95), paper(1.0)) } else { (ink(0.07), rgb(color, 1.0)) };
        self.boxed(r, fill, rgb(color, if on { 1.0 } else { 0.55 }), label, if label.chars().count() <= 5 { 12.0 } else { 10.0 }, c, 1, 5.0);
        self.hot(r, a);
    }

    /// `[-] label [+]` with the two ends tappable.
    pub fn stepper(&mut self, r: R, label: &str, dn: A, up: A) {
        let w = 34.0;
        self.boxed((r.0, r.1, w, r.3), ink(0.07), ink(0.28), "-", 16.0, ink(0.95), 1, 5.0);
        self.hot((r.0, r.1, w, r.3), dn);
        self.boxed((r.0 + r.2 - w, r.1, w, r.3), ink(0.07), ink(0.28), "+", 16.0, ink(0.95), 1, 5.0);
        self.hot((r.0 + r.2 - w, r.1, w, r.3), up);
        // Long names (an app's, an instrument's) shrink a little before they are cut.
        let n = label.chars().count();
        let size = if n <= 13 { 11.0 } else if n <= 16 { 9.0 } else { 8.0 };
        self.text((r.0 + w + 2.0, r.1, r.2 - 2.0 * w - 4.0, r.3), label, size, ink(0.9), 1);
    }
}

pub fn track_rgb(st: &Studio, t: usize) -> u32 {
    PALETTE[(st.p.tracks[t].color as usize) % PALETTE.len()]
}

pub fn clip_name_short(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        // No space before the dot ("Offbeat bass" is "Offbeat.", not "Offbeat .").
        s.chars().take(max.saturating_sub(1)).collect::<String>().trim_end().to_string() + "."
    }
}
