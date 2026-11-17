//! Anemone's face: the paged rows, the touch targets, the picture and the greeting bell, around the app that is in
//! `bloom.rs` (the eight shapes, the menu and the play view are unchanged).
//!
//! The Rove screen shows the focused shape's orbit, eight shape tiles, RUN and STOP ALL, and the shape's controls as four
//! pages of at most eight rows (RHYTHM, NOTES, VOICE, SHAPE), the last row of every page turning to the next. A tap on a row
//! picks it; a tap on its left or right half steps it down or up; the action rows (RANDOMIZE, RESTART, TEMPLE BELL) act on the
//! first tap. R1 still opens the full menu with every control, and the play view's dials and pads work as before.
//!
//! The bell: Anemone is silent when it opens (`no_app_plays_by_itself_when_opened`), so the temple bell (`bell.rs`) rings
//! once on the first thing you do after opening it (a touch, a pad, a key, a dial) and again from the TEMPLE BELL row or
//! the BELL key. It is the audio thread's: this side only counts requests (`Params::bell_ring`).

use super::bell;
use super::ui::*;
use super::*;
use crate::apps::pedalboard::canvas::Canvas;

pub const PAGES: usize = 4;
pub const PAGE_NAMES: [&str; PAGES] = ["RHYTHM", "NOTES", "VOICE", "SHAPE"];
/// Seconds a flare of a firing dot takes to fade.
const FLASH_SECS: f32 = 0.6;

/// One row of a page.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FaceRow {
    Sel(Selection),
    /// Rings the temple bell.
    Bell,
    /// Turns to the next page (the last row of every page).
    Page,
}

/// What the face remembers between frames.
pub struct FaceState {
    pub page: usize,
    /// The picked row of the page.
    pub row: usize,
    pub time: f32,
    /// Seconds since the bell was rung; large until it is.
    pub bell_age: f32,
    /// The bell has been rung for this opening of the app.
    pub greeted: bool,
    pub seen_fires: [u32; NUM_SHAPES],
    pub flash_outer: [f32; MAX_OUTER],
    pub flash_dot: [f32; MAX_DOTS],
    pub status: String,
    status_age: u32,
}

impl FaceState {
    pub fn new() -> FaceState {
        FaceState {
            page: 0,
            row: 0,
            time: 0.0,
            bell_age: 1.0e6,
            greeted: false,
            seen_fires: [0; NUM_SHAPES],
            flash_outer: [0.0; MAX_OUTER],
            flash_dot: [0.0; MAX_DOTS],
            status: String::new(),
            status_age: 0,
        }
    }
}

/// True when this input is the player doing something (not an idle frame): a pad, a dial, a button, a stick, a note.
pub fn is_action(i: &Input) -> bool {
    i.grid.iter().any(|g| *g)
        || i.top.iter().any(|g| *g)
        || i.knob1 != 0
        || i.knob2 != 0
        || i.nav_x != 0
        || i.navigation_steps != 0
        || i.knob1_press
        || i.knob2_press
        || i.nav_select
        || i.stick_click
        || i.shoulder_press.iter().any(|g| *g)
        || i.stick[0].abs() > 0.2
        || i.stick[1].abs() > 0.2
        || i.midi_keys.0.iter().any(|v| *v > 0)
}

impl BloomApp {
    // ------------------------------------------------------------------ the rows

    fn short_name(&self, sel: Selection) -> String {
        match sel {
            Selection::Running(_) => "RUN",
            Selection::Pattern(_) => "PATTERN",
            Selection::Dots(_) => "NOTE DOTS",
            Selection::OuterDots(_) => "TRIGGERS",
            Selection::Speed(_) => "SPEED",
            Selection::ClockMod(_) => "CLOCK",
            Selection::Probability(_) => "CHANCE",
            Selection::MasterBpm => "TEMPO",
            Selection::Scale(_) => "SCALE",
            Selection::Root(_) => "ROOT",
            Selection::OctaveRange(_) => "OCTAVES",
            Selection::OctaveTranspose(_) => "TRANSPOSE",
            Selection::MinNote(_) => "LOWEST NOTE",
            Selection::MaxNote(_) => "HIGHEST NOTE",
            Selection::VelMin(_) => "SOFTEST",
            Selection::ShapePlays(_) => "PLAYS",
            Selection::Engine(_) => "VOICE",
            Selection::Harmonics(_) => "HARMONICS",
            Selection::Timbre(_) => "TIMBRE",
            Selection::Decay(s) => {
                if self.note_routes[s].route() == crate::note_bus::INTERNAL {
                    "DECAY"
                } else {
                    "NOTE LENGTH"
                }
            }
            Selection::GateSource(_) => "GATE AUDIO",
            Selection::OuterAngleOffset(_) => "TRIGGER TURN",
            Selection::DotAngleOffset(_) => "DOT FAN",
            Selection::RingRotationOffset(_) => "RING TWIST",
            Selection::Direction(_) => "DIRECTION",
            Selection::TempoSync(_) => "TEMPO SYNC",
            Selection::Randomize(_) => "RANDOMIZE",
            Selection::Retrigger(_) => "RESTART",
            _ => "",
        }
        .to_string()
    }

    /// The rows of the page the face is on, for the focused shape.
    pub fn face_rows(&self) -> Vec<FaceRow> {
        use Selection as S;
        let s = self.focus_shape();
        let sp = &self.params.shapes[s];
        let sel: Vec<Selection> = match self.face.page.min(PAGES - 1) {
            0 => vec![
                S::Running(s),
                S::Pattern(s),
                S::Dots(s),
                S::OuterDots(s),
                if sp.tempo_sync.load(Ordering::Relaxed) { S::ClockMod(s) } else { S::Speed(s) },
                S::Probability(s),
                S::MasterBpm,
            ],
            1 => vec![S::Scale(s), S::Root(s), S::OctaveRange(s), S::OctaveTranspose(s), S::MinNote(s), S::MaxNote(s), S::VelMin(s)],
            2 => {
                let mut v = vec![S::ShapePlays(s)];
                if self.note_routes[s].route() == crate::note_bus::INTERNAL {
                    v.extend([S::Engine(s), S::Harmonics(s), S::Timbre(s), S::Decay(s)]);
                } else {
                    v.extend((0..self.note_routes[s].settings().len().min(3)).map(|i| S::InstSetting(s, i)));
                    v.push(S::Decay(s));
                }
                v.push(S::GateSource(s));
                v
            }
            _ => vec![S::OuterAngleOffset(s), S::DotAngleOffset(s), S::RingRotationOffset(s), S::Direction(s), S::TempoSync(s), S::Randomize(s), S::Retrigger(s)],
        };
        let mut rows: Vec<FaceRow> = sel.into_iter().map(FaceRow::Sel).collect();
        if self.face.page == 2 {
            rows.push(FaceRow::Bell);
        }
        rows.push(FaceRow::Page);
        rows
    }

    pub fn face_label(&self, r: FaceRow) -> String {
        match r {
            FaceRow::Page => format!("{} PAGE", PAGE_NAMES[self.face.page.min(PAGES - 1)]),
            FaceRow::Bell => "TEMPLE BELL".to_string(),
            FaceRow::Sel(sel @ Selection::InstSetting(..)) => self.leaf_name(sel).trim().to_uppercase(),
            FaceRow::Sel(sel) => self.short_name(sel),
        }
    }

    pub fn face_value(&self, r: FaceRow) -> String {
        match r {
            FaceRow::Page => format!("NEXT: {}", PAGE_NAMES[(self.face.page + 1) % PAGES]),
            FaceRow::Bell => "TAP TO RING".to_string(),
            FaceRow::Sel(Selection::Randomize(_) | Selection::Retrigger(_)) => "TAP".to_string(),
            FaceRow::Sel(Selection::MasterBpm) => format!("{:.0} BPM", self.params.master_bpm.get()),
            FaceRow::Sel(sel) => self.leaf_value(sel).to_uppercase().chars().take(24).collect(),
        }
    }

    /// Where the row's value sits on its range, 0 to 1; none where the row has no range.
    pub fn face_frac(&self, r: FaceRow) -> Option<f32> {
        let FaceRow::Sel(sel) = r else {
            return if r == FaceRow::Page { Some(self.face.page as f32 / (PAGES - 1) as f32) } else { None };
        };
        if let Some((a, lo, hi)) = self.usize_knob(sel) {
            return Some((a.load(Ordering::Relaxed).clamp(lo, hi) - lo) as f32 / (hi - lo).max(1) as f32);
        }
        if let Some(n) = self.knob(sel).norm() {
            return Some(n);
        }
        let p = &self.params;
        Some(match sel {
            Selection::MasterBpm => (p.master_bpm.get() - MIN_BPM) / (MAX_BPM - MIN_BPM),
            Selection::Running(s) => p.shapes[s].running.load(Ordering::Relaxed) as u8 as f32,
            Selection::TempoSync(s) => p.shapes[s].tempo_sync.load(Ordering::Relaxed) as u8 as f32,
            Selection::OctaveRange(s) => (p.shapes[s].octave_range.load(Ordering::Relaxed) as f32 - 1.0) / 3.0,
            Selection::OctaveTranspose(s) => (p.shapes[s].octave_transpose.load(Ordering::Relaxed) % 5) as f32 / 4.0,
            Selection::MinNote(s) => p.shapes[s].min_note.load(Ordering::Relaxed) as f32 / 127.0,
            Selection::MaxNote(s) => p.shapes[s].max_note.load(Ordering::Relaxed) as f32 / 127.0,
            Selection::VelMin(s) => p.shapes[s].vel_min.get().clamp(0.0, 1.0),
            Selection::Direction(s) => (p.shapes[s].direction.load(Ordering::Relaxed) % 3) as f32 / 2.0,
            _ => return None,
        })
    }

    pub fn face_texts(&self) -> Vec<RowText> {
        self.face_rows().into_iter().map(|r| RowText { label: self.face_label(r), value: self.face_value(r), frac: self.face_frac(r) }).collect()
    }

    /// Steps a row one way (`dir` -1 or +1): what a tap on its left or right half does, and what `-` and `+` do on the SNAP.
    pub fn face_step(&mut self, r: FaceRow, dir: i32) {
        let dir = dir.signum();
        if dir == 0 {
            return;
        }
        match r {
            FaceRow::Page => self.face_turn_page(dir),
            FaceRow::Bell => self.ring_bell(),
            FaceRow::Sel(sel) => match sel {
                Selection::Randomize(_) | Selection::Retrigger(_) | Selection::RandomizeAll => self.reset(sel),
                Selection::MasterBpm => {
                    let b = (self.params.master_bpm.get() + 5.0 * dir as f32).clamp(MIN_BPM, MAX_BPM);
                    self.params.master_bpm.set(b);
                }
                Selection::VelMin(s) => {
                    let v = (self.params.shapes[s].vel_min.get() + 0.05 * dir as f32).clamp(0.0, 1.0);
                    self.params.shapes[s].vel_min.set(v);
                }
                _ => {
                    if matches!(self.knob(sel), Knob::F(..)) {
                        let k = self.knob(sel);
                        if let Some(n) = k.norm() {
                            k.set(n + 0.05 * dir as f32);
                        }
                    } else {
                        self.edit(sel, dir);
                    }
                }
            },
        }
    }

    pub fn face_turn_page(&mut self, dir: i32) {
        self.face.page = (self.face.page as i32 + dir.signum()).rem_euclid(PAGES as i32) as usize;
        self.face.row = 0;
    }

    /// The row the face has picked, clamped to the page.
    pub fn face_row(&self) -> FaceRow {
        let rows = self.face_rows();
        rows[self.face.row.min(rows.len() - 1)]
    }

    pub fn face_next_row(&mut self) {
        let n = self.face_rows().len();
        self.face.row = (self.face.row + 1) % n;
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.face.status = s.into();
        self.face.status_age = 0;
    }

    /// Stops every shape and ends the bell (STOP ALL).
    pub fn hush(&mut self) {
        for s in self.params.shapes.iter() {
            s.running.store(false, Ordering::Relaxed);
        }
        self.params.bell_kill.fetch_add(1, Ordering::Relaxed);
        self.say("ALL STOPPED");
    }

    // ------------------------------------------------------------------ the bell

    /// Rings the temple bell once, tuned to the key of the focused shape. Never allocates; the audio thread does the rest.
    pub fn ring_bell(&mut self) {
        let root = self.params.shapes[self.focus_shape()].root.load(Ordering::Relaxed);
        self.params.bell_note.store(bell::prime_midi_for_root(root), Ordering::Relaxed);
        self.params.bell_ring.fetch_add(1, Ordering::Relaxed);
        self.face.bell_age = 0.0;
        self.face.greeted = true;
    }

    /// How many times the bell has been rung (the audio thread strikes once per count).
    pub fn bell_rings(&self) -> u32 {
        self.params.bell_ring.load(Ordering::Relaxed)
    }

    /// The first thing the player does after the app opens rings the bell, once.
    pub fn greet(&mut self) {
        if !self.face.greeted {
            self.ring_bell();
        }
    }

    // ------------------------------------------------------------------ touch

    pub fn face_pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            return;
        }
        let was_greeted = self.face.greeted;
        self.greet();
        if self.layout.is_snap() || self.kit.menu {
            return;
        }
        for h in hits() {
            if !h.contains(x, y) {
                continue;
            }
            match h.id {
                HitId::Orbit | HitId::Run => self.toggle_running(),
                HitId::Tile(i) => self.set_focus_shape(i.min(NUM_SHAPES - 1)),
                HitId::StopAll => self.hush(),
                HitId::Row(i) => {
                    let rows = self.face_rows();
                    let Some(&row) = rows.get(i) else { return };
                    // the first tap of all, on the bell row, has just rung it: do not ring twice
                    if row == FaceRow::Bell && !was_greeted {
                        self.face.row = i;
                        return;
                    }
                    let acts_at_once = matches!(row, FaceRow::Page | FaceRow::Bell | FaceRow::Sel(Selection::Randomize(_) | Selection::Retrigger(_)));
                    if self.face.row == i || acts_at_once {
                        self.face.row = i;
                        let mid = h.x + h.w / 2.0;
                        self.face_step(row, if x >= mid { 1 } else { -1 });
                    } else {
                        self.face.row = i;
                    }
                }
            }
            return;
        }
    }

    // ------------------------------------------------------------------ the picture

    /// One screen frame: the clocks, the flares of the notes that just fired.
    pub fn face_advance(&mut self) {
        let dt = 1.0 / 60.0;
        self.face.time += dt;
        self.face.bell_age = (self.face.bell_age + dt).min(1.0e6);
        if !self.face.status.is_empty() {
            self.face.status_age += 1;
            if self.face.status_age > 180 {
                self.face.status.clear();
            }
        }
        for f in self.face.flash_outer.iter_mut().chain(self.face.flash_dot.iter_mut()) {
            *f = (*f - dt / FLASH_SECS).max(0.0);
        }
        let focus = self.focus_shape();
        for s in 0..NUM_SHAPES {
            let sp = &self.params.shapes[s];
            let n = sp.fires.load(Ordering::Relaxed);
            if n != self.face.seen_fires[s] {
                self.face.seen_fires[s] = n;
                if s == focus {
                    let (o, d) = (sp.last_fired_outer.load(Ordering::Relaxed), sp.last_fired_dot.load(Ordering::Relaxed));
                    if o < MAX_OUTER {
                        self.face.flash_outer[o] = 1.0;
                    }
                    if d < MAX_DOTS {
                        self.face.flash_dot[d] = 1.0;
                    }
                }
            }
        }
    }

    pub fn face_hint(&self) -> String {
        if !self.face.status.is_empty() {
            return self.face.status.clone();
        }
        let running = self.params.shapes[self.focus_shape()].running.load(Ordering::Relaxed);
        if self.layout.is_snap() {
            return String::new();
        }
        if running {
            "TAP A ROW, THEN ITS LEFT OR RIGHT HALF".to_string()
        } else {
            "TAP THE ORBIT OR RUN TO START".to_string()
        }
    }

    /// The two dials the play view is turning, in words (the hardware path shown on the picture).
    pub fn face_dials(&self) -> String {
        let col = self.kit.column(self);
        let d: Vec<String> = col.dials.iter().take(2).map(|d| format!("{} {}", d.label, d.value)).collect();
        format!("{}: {}", col.layer.to_uppercase(), d.join(" | ")).to_uppercase()
    }

    pub fn paint(&mut self) -> Vec<u8> {
        let on_snap = self.layout.is_snap();
        let (cw, ch) = if on_snap { (SNAP_W, SNAP_H) } else { (W, H) };
        let mut c = Canvas::new(cw as usize, ch as usize);
        let rows = self.face_texts();
        let vis = self.bloom_visual();
        let hint = self.face_hint();
        let dials = if on_snap { String::new() } else { self.face_dials() };
        let running: [bool; 8] = std::array::from_fn(|i| self.params.shapes[i].running.load(Ordering::Relaxed));
        let sc = Scene {
            vis: &vis,
            flash_outer: &self.face.flash_outer,
            flash_dot: &self.face.flash_dot,
            bell_age: self.face.bell_age,
            rows: &rows,
            focus: self.face.row.min(rows.len() - 1),
            page: self.face.page,
            page_name: PAGE_NAMES[self.face.page.min(PAGES - 1)],
            running,
            hint: &hint,
            dials: &dials,
            shift: self.snap.shift,
            keys: snap::KEYS,
        };
        if on_snap {
            paint_snap(&mut c, &sc);
        } else {
            paint_rove(&mut c, &sc);
        }
        c.px
    }
}
