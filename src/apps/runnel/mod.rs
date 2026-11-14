//! Runnel: a tracker for the Rove. Eight tracks run down the screen as columns, each row is a sixteenth note, and
//! every cell holds a note, an instrument slot, a volume and one effect command. Patterns of 16, 32 or 64 rows are
//! chained in a song order and played by the project clock.
//!
//! Everything is reachable without touch: the cursor moves with the D-pad (left and right through the fields, up and
//! down through the rows), `-` and `+` (the first knob) change the value under it, SHIFT (L1) turns the pads into a
//! legend of commands, and the four soft keys F1 to F4 are labelled on screen. Touch is an addition at 800x480.
//!
//! The sound is reused: the Analog Drums voices (DRUMS), the Acid Lab bass (BASS), Cairn's six-voice poly (KEYS, LEAD,
//! PLUCK), the shared room and limiter. Samples are not played: the sampler's engine is not reusable in a few lines.
//! See docs/RUNNEL.md.
//!
//! The project is plain data in `model.rs`, the audio is in `engine.rs`, the files in `files.rs`, the screens in
//! `views.rs` and `ui.rs`. A 320 x 240 layout can be added beside the 800 x 480 one without touching the first three.

#![allow(dead_code)]

pub mod engine;
pub mod files;
pub mod model;
pub mod songs;
pub mod ui;
mod views;

#[cfg(test)]
pub(crate) mod tests;

use crate::app::{App, DawExtra, Input, RowShape, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::{Clock, Snap, Transport};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::*;
use model::*;
use songs::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;
use views::{HEAD_COUNT, ROWS_SHOWN};

pub const NAME: &str = "Runnel";
pub const ID: &str = "runnel";
const MAX_UNDO: usize = 64;

const BG: Rgb565 = Rgb565::new(2, 4, 4);
const INKC: Rgb565 = Rgb565::new(28, 56, 28);
const DIM: Rgb565 = Rgb565::new(12, 24, 16);

/// Where exports are written: the SD card's `exports` folder.
pub fn export_dir() -> PathBuf {
    crate::apps::sd_browser::sd_root().join("exports")
}

/// The place the cursor is: a row, a track and a field of it, or one of the strip fields above the grid.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cursor {
    pub row: usize,
    pub track: usize,
    pub field: usize,
    pub head: Option<usize>,
}

/// What the audio thread is given.
pub struct Wiring {
    pub sh: Arc<Shared>,
    pub clock: Arc<Transport>,
    pub mix_level: Arc<crate::util::AtomicF32>,
    pub ext_mix_level: Arc<crate::util::AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
}

pub struct RunnelApp {
    pub p: Project,
    pub sh: Arc<Shared>,
    pub transport: Arc<Transport>,
    wiring: Option<Wiring>,
    pub(crate) undo: Vec<Project>,
    pub(crate) redo: Vec<Project>,
    gest: bool,
    pub view: View,
    pub cur: Cursor,
    pub top_row: usize,
    /// The anchor of a block selection, and whether moving the cursor is stretching it.
    pub anchor: Option<(usize, usize)>,
    pub stretching: bool,
    pub rec: bool,
    pub shift: bool,
    shift_touch: bool,
    pub slot: usize,
    pub slot_names: [Option<String>; files::SLOTS],
    dir: PathBuf,
    pub export_dir: PathBuf,
    export_job: Arc<Mutex<Option<Result<files::Exported, String>>>>,
    exporting: bool,
    pub last_export: String,
    pub status: String,
    status_age: u32,
    pub widgets: Vec<Wid>,
    down: bool,
    prev_pads: [bool; 16],
    dirty: bool,
    since_save: u32,
    frames: u32,
}

impl RunnelApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> RunnelApp {
        let sh = Arc::new(Shared::new());
        let (mix_level, ext_mix_level) = mixer_bus.register(NAME, &modbus);
        let bus_mix = audio_bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let transport = Arc::new(Transport::new(clock));
        let wiring = Wiring { sh: Arc::clone(&sh), clock: Arc::clone(&transport), mix_level, ext_mix_level, bus_mix };
        // A fresh project is never empty: the first starter, already a song, so one tap on PLAY is music.
        let mut p = Project::default();
        apply_starter(&mut p, 0);
        let mut app = RunnelApp {
            p,
            sh,
            transport,
            wiring: Some(wiring),
            undo: Vec::new(),
            redo: Vec::new(),
            gest: false,
            view: View::Pattern,
            cur: Cursor::default(),
            top_row: 0,
            anchor: None,
            stretching: false,
            rec: false,
            shift: false,
            shift_touch: false,
            slot: 1,
            slot_names: Default::default(),
            dir: files::dir_for(&crate::util::instance::save_key(ID)),
            export_dir: export_dir(),
            export_job: Arc::new(Mutex::new(None)),
            exporting: false,
            last_export: String::new(),
            status: String::new(),
            status_age: 0,
            widgets: Vec::new(),
            down: false,
            prev_pads: [false; 16],
            dirty: false,
            since_save: 0,
            frames: 0,
        };
        app.sync();
        app.transport.set_bpm(app.p.bpm);
        app
    }

    // ------------------------------------------------------------------ state

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    /// Publishes the project to the audio thread.
    pub fn sync(&mut self) {
        self.sh.publish(&self.p);
    }

    fn mark(&mut self) {
        self.dirty = true;
    }

    /// One undo step per gesture: the first edit of a gesture keeps the project as it was.
    pub(crate) fn edit(&mut self, f: impl FnOnce(&mut Project)) {
        if !self.gest {
            self.undo.push(self.p.clone());
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.gest = true;
        }
        f(&mut self.p);
        self.sync();
        self.mark();
    }

    /// A new gesture starts: the next edit makes a new undo step.
    pub(crate) fn gesture(&mut self) {
        self.gest = false;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The selected block, if there is one: from the anchor to the cursor.
    pub fn selection(&self) -> Option<Block> {
        let a = self.anchor?;
        if self.cur.head.is_some() {
            return None;
        }
        Some(Block::between(a, (self.cur.row, self.cur.track)))
    }

    // ------------------------------------------------------------------ cursor

    /// Moves the cursor one field left or right; past the last field it goes to the next track.
    pub fn move_field(&mut self, d: i32) {
        if let Some(h) = self.cur.head {
            self.cur.head = Some((h as i32 + d).rem_euclid(HEAD_COUNT as i32) as usize);
            return;
        }
        let g = (self.cur.track * FIELDS + self.cur.field) as i32;
        let n = (TRACKS * FIELDS) as i32;
        let g = (g + d).rem_euclid(n) as usize;
        self.cur.track = g / FIELDS;
        self.cur.field = g % FIELDS;
    }

    /// Moves the cursor a whole track left or right (SHIFT with left and right), keeping the field.
    pub fn move_track(&mut self, d: i32) {
        if self.cur.head.is_none() {
            self.cur.track = (self.cur.track as i32 + d).rem_euclid(TRACKS as i32) as usize;
        }
    }

    /// Moves the cursor up or down `d` rows. Up from the first row steps into the strip, down from the strip returns.
    pub fn move_row(&mut self, d: i32) {
        let len = self.p.cur_len() as i32;
        if self.cur.head.is_some() {
            if d > 0 {
                self.cur.head = None;
                self.cur.row = 0;
            }
        } else if d < 0 && self.cur.row == 0 {
            self.cur.head = Some(0);
        } else {
            self.cur.row = (self.cur.row as i32 + d).clamp(0, len - 1) as usize;
        }
        self.follow();
    }

    /// Scrolls the grid so the cursor row is on screen.
    pub fn follow(&mut self) {
        let len = self.p.cur_len();
        if self.cur.row >= len {
            self.cur.row = len - 1;
        }
        if self.cur.row < self.top_row {
            self.top_row = self.cur.row;
        }
        if self.cur.row >= self.top_row + ROWS_SHOWN {
            self.top_row = self.cur.row + 1 - ROWS_SHOWN;
        }
        self.top_row = self.top_row.min(len.saturating_sub(ROWS_SHOWN));
    }

    // ------------------------------------------------------------------ doing things

    pub fn play_toggle(&mut self) {
        self.transport.toggle();
    }

    pub fn set_tempo(&mut self, bpm: f32) {
        self.p.bpm = bpm.clamp(40.0, 220.0);
        self.transport.set_bpm(self.p.bpm);
        self.mark();
    }

    pub fn set_view(&mut self, v: View) {
        self.view = v;
    }

    pub fn press(&mut self, id: Id) {
        self.gesture();
        match id {
            Id::Play => self.play_toggle(),
            Id::TempoDown => self.set_tempo(self.p.bpm - 1.0),
            Id::TempoUp => self.set_tempo(self.p.bpm + 1.0),
            Id::Tab(v) => self.set_view(v),
            _ => {}
        }
    }

    /// Touch and mouse, in the panel's 784 x 360 units; (-1, -1) is a release.
    pub fn pointer(&mut self, x: f32, y: f32) {
        if self.widgets.is_empty() {
            self.extra();
        }
        if x < 0.0 {
            self.down = false;
            self.gesture();
            return;
        }
        let first = !self.down;
        self.down = true;
        let Some(w) = self.widgets.iter().rev().find(|w| inside(w.r, x, y)).copied() else { return };
        if first {
            match w.id {
                Id::Grid => self.tap_grid(x, y),
                Id::Head(i) => self.cur.head = Some(i as usize),
                id => self.press(id),
            }
        }
    }

    /// A tap in the grid: the cursor goes to the field under the finger.
    fn tap_grid(&mut self, x: f32, y: f32) {
        let len = self.p.cur_len();
        let t = ((x - views::ROW_NUM_W) / views::COL_W).floor().clamp(0.0, TRACKS as f32 - 1.0) as usize;
        let inside_col = (x - views::ROW_NUM_W - t as f32 * views::COL_W).max(0.0);
        let field = [(27.0, 0), (38.0, 1), (57.0, 2), (68.0, 3), (f32::MAX, 4)].iter().find(|(edge, _)| inside_col < *edge).map(|(_, f)| *f).unwrap_or(0);
        self.cur.head = None;
        self.cur.track = t;
        if y >= views::GRID_Y {
            let r = ((y - views::GRID_Y) / views::ROW_H).floor().max(0.0) as usize + self.top_row;
            self.cur.row = r.min(len - 1);
            self.cur.field = field;
        } else {
            self.cur.field = F_NOTE;
        }
        self.follow();
    }

    // ------------------------------------------------------------------ hardware

    fn handle(&mut self, input: &Input) {
        self.shift = input.shoulders[0] || self.shift_touch;
        // knob2 also carries the D-pad's left and right: what is left over is the real knob
        let knob2 = input.knob2 - input.nav_x;
        if knob2 != 0 {
            self.set_tempo(self.p.bpm + knob2 as f32 * if self.shift { 10.0 } else { 1.0 });
        }
        if input.nav_x != 0 {
            if self.shift { self.move_track(input.nav_x.signum()) } else { self.move_field(input.nav_x.signum()) }
        }
        if input.navigation_steps != 0 {
            let d = input.navigation_steps.signum();
            self.move_row(if self.shift { d * 16 } else { d });
        }
        if input.knob1_press || input.nav_select {
            self.press(Id::Play);
        }
        self.prev_pads = input.grid;
    }

    fn lights(&self) -> [PadColor; 16] {
        [PadColor::Off; 16]
    }
}

impl App for RunnelApp {
    fn instance_params(&self) -> Vec<crate::app::Param> {
        let p = |label: &str, value: String, norm: f32| crate::app::Param { label: label.to_string(), value, norm: Some(norm) };
        vec![
            p("Key", ROOT_NAMES[self.p.root as usize].to_string(), self.p.root as f32 / 11.0),
            p("Scale", SCALES[self.p.scale as usize].0.to_string(), self.p.scale as f32 / 5.0),
            p("Tempo", format!("{:.0} BPM", self.p.bpm), (self.p.bpm - 40.0) / 180.0),
        ]
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        for s in saved {
            let Some(n) = s.norm.filter(|n| n.is_finite()).map(|n| n.clamp(0.0, 1.0)) else { continue };
            match s.label.as_str() {
                "Key" => self.p.root = (n * 11.0).round() as u8,
                "Scale" => self.p.scale = (n * 5.0).round() as u8,
                "Tempo" => self.set_tempo(40.0 + n * 180.0),
                _ => {}
            }
        }
        self.sync();
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn hint(&self) -> String {
        "D-PAD CURSOR \u{B7} KNOB1 -/+ \u{B7} L1 SHIFT \u{B7} PADS PLAY".to_string()
    }
    fn needs_background_audio(&self) -> bool {
        self.running() || self.sh.meters[TRACKS].get() > 0.002
    }
    fn on_exit(&mut self) {
        self.down = false;
        self.prev_pads = [false; 16];
        self.rec = false;
        if self.dirty {
            let _ = files::save_to(&self.dir, 0, &self.p);
            self.dirty = false;
        }
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.lights()
    }
    fn running(&self) -> Option<bool> {
        Some(self.transport.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.transport.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.play_toggle();
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        SlintExtra::Daw(self.extra())
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let row = |a: &str, b: String| (a.to_string(), b, false);
        vec![
            row("Key", ROOT_NAMES[self.p.root as usize].to_string()),
            row("Scale", SCALES[self.p.scale as usize].0.to_string()),
            row("Tempo", format!("{:.0} BPM", self.p.bpm)),
            row("Swing", format!("{:.0}%", self.p.swing * 100.0)),
            row("Plays", if self.p.song_mode { "Song".into() } else { "Pattern".into() }),
            row("Pattern", format!("{:02X}", self.p.pat)),
            row("Space", format!("{:.0}%", self.p.space * 100.0)),
            row("Volume", format!("{:.0}%", self.p.master * 100.0)),
        ]
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        vec![
            RowShape::choice(self.p.root as usize, 12),
            RowShape::choice(self.p.scale as usize, SCALES.len()),
            RowShape::slider(self.p.bpm, 40.0, 220.0),
            RowShape::Slider((self.p.swing * 2.5).clamp(0.0, 1.0)),
            RowShape::choice(self.p.song_mode as usize, 2),
            RowShape::choice(self.p.pat as usize, PATTERNS),
            RowShape::Slider(self.p.space.clamp(0.0, 1.0)),
            RowShape::Slider(self.p.master.clamp(0.0, 1.0)),
        ]
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let d = delta.signum();
        self.gesture();
        match index {
            0 => self.edit(|p| p.root = (p.root as i32 + d).rem_euclid(12) as u8),
            1 => self.edit(|p| p.scale = (p.scale as i32 + d).rem_euclid(SCALES.len() as i32) as u8),
            2 => self.set_tempo(self.p.bpm + delta as f32),
            3 => self.edit(|p| p.swing = (p.swing + d as f32 * 0.025).clamp(0.0, 0.4)),
            4 => self.edit(|p| p.song_mode = !p.song_mode),
            5 => {
                self.edit(|p| p.pat = (p.pat as i32 + d).rem_euclid(PATTERNS as i32) as u8);
                self.follow();
            }
            6 => self.edit(|p| p.space = (p.space + d as f32 * 0.05).clamp(0.0, 1.0)),
            7 => self.edit(|p| p.master = (p.master + d as f32 * 0.05).clamp(0.0, 1.0)),
            _ => {}
        }
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > 240 {
                self.status.clear();
            }
        }
        self.handle(input);
        // A project that has changed is kept as the AUTO slot every few seconds, so a pulled plug costs seconds.
        if self.dirty {
            self.since_save += 1;
            if self.since_save > 900 {
                self.since_save = 0;
                if files::save_to(&self.dir, 0, &self.p).is_ok() {
                    self.dirty = false;
                }
            }
        }
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(RunnelProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INKC)).draw(fb).ok();
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INKC);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let lines = [
            format!("{}   Pattern {:02X}   {}", self.view.name(), self.p.pat, self.p.key_name()),
            format!("Tempo {:.0}   {}   {}", self.p.bpm, if self.running() { "playing" } else { "stopped" }, if self.p.song_mode { "song" } else { "pattern" }),
        ];
        for (i, l) in lines.iter().enumerate() {
            Text::new(l, Point::new(16, 60 + i as i32 * 16), ink).draw(fb).ok();
        }
        Text::new(&self.hint(), Point::new(16, 340), dim).draw(fb).ok();
    }
}

pub struct RunnelProcessor {
    w: Wiring,
    eng: Engine,
    l: [f32; MAXB],
    r: [f32; MAXB],
    mono: [f32; MAXB],
}

impl RunnelProcessor {
    pub fn new(w: Wiring) -> RunnelProcessor {
        RunnelProcessor { w, eng: Engine::new(48_000.0), l: [0.0; MAXB], r: [0.0; MAXB], mono: [0.0; MAXB] }
    }
}

impl AudioProcessor for RunnelProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        let snap = self.w.clock.snap();
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            let sub = Snap { beat: snap.beat_at(done, sample_rate), ..snap };
            self.eng.render(&self.w.sh, &sub, sample_rate, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
                if ch == 1 {
                    buffer[at] += (self.l[i] + self.r[i]) * 0.5 * master;
                } else {
                    buffer[at] += self.l[i] * master;
                    buffer[at + 1] += self.r[i] * master;
                }
                self.mono[i] = (self.l[i] + self.r[i]) * 0.5;
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.mono[..n]);
            }
            done += n;
        }
        self.w.clock.end_block(frames, sample_rate);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(RunnelApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}
