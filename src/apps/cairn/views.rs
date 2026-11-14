//! Cairn's six screens, each built as a list of cells and widgets (see `ui.rs`). Nothing here changes the project: it
//! only reads the app's state and the audio thread's published position.

use super::engine::{sound_name, Shared};
use super::ideas::STARTERS;
use super::model::*;
use super::ui::*;
use super::CairnApp;
use crate::app::DawExtra;
use std::sync::atomic::Ordering::Relaxed;

/// How many cells one page of the grid shows.
pub const PAGE: usize = 16;
const COL_W: f32 = 49.0;
const ROW_H: f32 = 48.0;
const GRID_Y: f32 = 100.0;
const KEYS_Y: f32 = 294.0;
const COACH_Y: f32 = 344.0;

impl CairnApp {
    /// The note name of a degree on a track, for the key caps and the grid's left edge.
    pub fn degree_name(&self, track: usize, deg: i32) -> &'static str {
        ROOT_NAMES[(midi_of(track, self.p.root, self.p.scale, deg).rem_euclid(12)) as usize]
    }

    /// The degree a grid row stands for (row 0 is the top).
    pub fn row_degree(&self, row: usize) -> i32 {
        self.row_off[self.track] + 3 - row as i32
    }

    pub fn running(&self) -> bool {
        self.transport.running()
    }

    /// The step the audio thread played last, if it is playing.
    fn playhead(&self) -> Option<usize> {
        let p = self.sh.pos.load(Relaxed);
        (self.running() && p >= 0).then_some(p as usize)
    }

    pub fn frame(&mut self) -> Frame {
        let mut f = Frame::default();
        self.top_bar(&mut f);
        match self.view {
            View::Loop => self.loop_view(&mut f),
            View::Song => self.song_view(&mut f),
            View::Mix => self.mix_view(&mut f),
            View::Setup => self.setup_view(&mut f),
            View::File => self.file_view(&mut f),
        }
        self.coach_line(&mut f);
        f
    }

    pub fn extra(&mut self) -> DawExtra {
        let f = self.frame();
        self.widgets = f.widgets;
        DawExtra { cells: f.cells, w: W, h: H }
    }

    fn top_bar(&self, f: &mut Frame) {
        let playing = self.running();
        f.button(Id::Play, (0.0, 0.0, 96.0, 48.0), if playing { "STOP" } else { "PLAY" }, playing, None);
        f.button(Id::Rec, (98.0, 0.0, 64.0, 48.0), "REC", self.rec, Some(REC_RED));
        if self.undo.is_empty() { f.ghost((164.0, 0.0, 56.0, 48.0), "UNDO") } else { f.button(Id::Undo, (164.0, 0.0, 56.0, 48.0), "UNDO", false, None) }
        if self.redo.is_empty() { f.ghost((222.0, 0.0, 56.0, 48.0), "REDO") } else { f.button(Id::Redo, (222.0, 0.0, 56.0, 48.0), "REDO", false, None) }
        f.button(Id::TempoDown, (280.0, 0.0, 44.0, 48.0), "-", false, None);
        f.text((326.0, 0.0, 66.0, 48.0), &format!("{:.0} BPM", self.p.bpm), TEXT, ink(1.0), 1);
        f.button(Id::TempoUp, (394.0, 0.0, 44.0, 48.0), "+", false, None);
        for (i, v) in VIEWS.iter().enumerate() {
            f.button(Id::Tab(*v), (440.0 + i as f32 * 69.0, 0.0, 67.0, 48.0), v.name(), *v == self.view, None);
        }
    }

    fn coach_line(&self, f: &mut Frame) {
        let (text, hot) = if !self.status.is_empty() { (self.status.clone(), true) } else { (self.coach_text().unwrap_or_default(), false) };
        f.text((0.0, COACH_Y, 580.0, 16.0), &text, TEXT, if hot { accent(1.0) } else { ink(0.78) }, 0);
        let at = self.sh.pos.load(Relaxed);
        let info = if self.running() && at >= 0 {
            let scene = if self.sh.song_mode.load(Relaxed) && self.sh.pos_block.load(Relaxed) >= 0 { self.p.blocks.get(self.sh.pos_block.load(Relaxed) as usize).map(|b| b.scene as usize).unwrap_or(0) } else { self.p.scene as usize };
            format!("{} \u{b7} BAR {}", SCENE_LETTERS[scene.min(SCENES - 1)], at / 16 + 1)
        } else {
            self.p.key_name()
        };
        f.text((584.0, COACH_Y, 200.0, 16.0), &info, TEXT, ink(0.78), 2);
    }

    // ------------------------------------------------------------------ LOOP

    fn loop_view(&self, f: &mut Frame) {
        let t = self.track;
        let color = TRACK_RGB[t];
        for i in 0..TRACKS {
            let r = (i as f32 * 66.0, 50.0, 64.0, 48.0);
            let sel = i == t;
            let muted = self.p.mute[i];
            let (fill, line, text) = if muted {
                (ink(0.04), if sel { rgb(TRACK_RGB[i], 1.0) } else { ink(0.25) }, ink(0.45))
            } else if sel {
                (rgb(TRACK_RGB[i], 0.92), rgb(TRACK_RGB[i], 1.0), paper(1.0))
            } else {
                (rgb(TRACK_RGB[i], 0.16), rgb(TRACK_RGB[i], 0.7), ink(0.95))
            };
            f.cells.push(crate::app::DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: if muted { format!("-{}", TRACK_NAMES[i]) } else { TRACK_NAMES[i].to_string() }, ink: text, size: TEXT, align: 1, radius: 4.0 });
            // a sliver of level under the name, so a quiet track is seen to be quiet
            f.rect((r.0 + 6.0, r.1 + r.3 - 8.0, (r.2 - 12.0) * self.p.level[i], 3.0), if sel && !muted { paper(0.7) } else { rgb(TRACK_RGB[i], 0.8) }, NOPAINT, 1.0);
            f.widgets.push(Wid { r, id: Id::Track(i as u8) });
        }
        f.button(Id::Idea, (398.0, 50.0, 78.0, 48.0), "IDEA", false, Some(color));
        if self.p.bars > 1 { f.button(Id::Bar, (478.0, 50.0, 66.0, 48.0), &format!("BAR {}/{}", self.page + 1, self.p.bars), false, None) } else { f.ghost((478.0, 50.0, 66.0, 48.0), "BAR 1") }
        if is_drum(t) {
            f.ghost((546.0, 50.0, 48.0, 48.0), "UP");
            f.ghost((596.0, 50.0, 48.0, 48.0), "DN");
        } else {
            f.button(Id::Up, (546.0, 50.0, 48.0, 48.0), "UP", false, None);
            f.button(Id::Down, (596.0, 50.0, 48.0, 48.0), "DN", false, None);
        }
        f.button(Id::Clear, (646.0, 50.0, 66.0, 48.0), "CLEAR", false, None);
        let sname: String = if is_drum(t) { crate::apps::analog_drums::kits::Kit::from_index(self.p.kit as usize).name().chars().take(8).collect() } else { sound_name(t, self.p.sounds[t]).to_string() };
        f.button(Id::Sound, (714.0, 50.0, 70.0, 48.0), &sname, false, None);

        // the grid
        let scene = self.p.scene as usize;
        let steps = self.p.steps();
        let head = self.playhead().filter(|h| *h / PAGE == self.page);
        let clip = self.p.clip(scene, t);
        for row in 0..4 {
            for col in 0..PAGE {
                let step = self.page * PAGE + col;
                let r = (col as f32 * COL_W, GRID_Y + row as f32 * ROW_H, COL_W, ROW_H);
                let inset = (r.0 + 1.5, r.1 + 1.5, r.2 - 3.0, r.3 - 3.0);
                if step >= steps {
                    f.rect(inset, ink(0.015), ink(0.08), 3.0);
                    continue;
                }
                let cell = clip.cells[step];
                let group = (col / 4) % 2 == 0;
                let (on, tail, vel) = if is_drum(t) {
                    (cell.lanes() >> row & 1 == 1, false, cell.vel)
                } else {
                    let d = self.row_degree(row);
                    let start = covering(clip, step, d);
                    (cell.has_degree(d), start.map_or(false, |s| s != step), start.map_or(0, |s| clip.cells[s].vel))
                };
                let root_row = !is_drum(t) && self.row_degree(row).rem_euclid(scale_len(self.p.scale)) == 0;
                let fill = if on { rgb(color, if vel >= 100 { 1.0 } else { 0.8 }) } else if tail { rgb(color, 0.38) } else if root_row { ink(if group { 0.13 } else { 0.1 }) } else { ink(if group { 0.07 } else { 0.035 }) };
                f.rect(inset, fill, if on { rgb(color, 1.0) } else { ink(0.22) }, 3.0);
                if col == 0 {
                    let label = if is_drum(t) { DRUM_LANES[t][row].to_string() } else { self.degree_name(t, self.row_degree(row)).to_string() };
                    let tc = if on { rgb(0x0B0E12, 1.0) } else { rgb(color, 0.9) };
                    f.text((r.0 + 2.0, r.1, r.2 - 2.0, r.3), &label, TEXT, tc, 0);
                }
                f.widgets.push(Wid { r, id: Id::Cell(row as u8, col as u8) });
            }
        }
        if let Some(h) = head {
            let x = (h % PAGE) as f32 * COL_W;
            f.rect((x, GRID_Y, COL_W, 4.0 * ROW_H), accent(0.16), accent(1.0), 3.0);
        }
        if !is_drum(t) {
            // notes outside the four rows are not lost: say how many are up there and down there
            let (mut above, mut below) = (0, 0);
            for c in clip.cells.iter().take(steps) {
                for d in c.degrees() {
                    if d > self.row_degree(0) { above += 1 } else if d < self.row_degree(3) { below += 1 }
                }
            }
            if above > 0 { f.text((600.0, GRID_Y, 182.0, 18.0), &format!("{above} NOTES ABOVE"), TEXT, ink(0.8), 2) }
            if below > 0 { f.text((600.0, GRID_Y + 4.0 * ROW_H - 18.0, 182.0, 18.0), &format!("{below} NOTES BELOW"), TEXT, ink(0.8), 2) }
        }

        // the keys
        let rec_line = if self.rec { rgb(REC_RED, 1.0) } else { NOPAINT };
        if is_drum(t) {
            for lane in 0..LANES {
                let r = (lane as f32 * 196.0, KEYS_Y, 194.0, 48.0);
                let lit = self.pad_flash[lane] > 0;
                f.button(Id::Pad(lane as u8), r, DRUM_LANES[t][lane], lit, Some(color));
                if self.rec { f.rect((r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), NOPAINT, rec_line, 4.0) }
            }
        } else {
            f.button(Id::OctDown, (0.0, KEYS_Y, 48.0, 48.0), "OCT-", false, None);
            f.button(Id::OctUp, (736.0, KEYS_Y, 48.0, 48.0), "OCT+", false, None);
            for i in 0..8 {
                let deg = self.row_off[t] + i as i32;
                let r = (48.0 + i as f32 * 86.0, KEYS_Y, 84.0, 48.0);
                let root = deg.rem_euclid(scale_len(self.p.scale)) == 0;
                let lit = self.key_flash[i] > 0;
                let label = self.degree_name(t, deg);
                f.button(Id::Key(i as u8), r, label, lit, Some(color));
                if root && !lit { f.rect((r.0 + 3.0, r.1 + r.3 - 7.0, r.2 - 6.0, 3.0), rgb(color, 1.0), NOPAINT, 1.0) }
                if self.rec { f.rect((r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), NOPAINT, rec_line, 4.0) }
            }
        }
    }

    // ------------------------------------------------------------------ SONG

    fn song_view(&self, f: &mut Frame) {
        f.button(Id::Build, (0.0, 50.0, 230.0, 48.0), "BUILD A SONG", true, None);
        f.button(Id::SongMode, (232.0, 50.0, 170.0, 48.0), if self.p.song_mode { "PLAYS: SONG" } else { "PLAYS: LOOP" }, self.p.song_mode, None);
        let secs = self.p.song_seconds() as u32;
        let info = if self.p.blocks.is_empty() { "NO SONG YET".to_string() } else { format!("{} BLOCKS \u{b7} {}:{:02}", self.p.blocks.len(), secs / 60, secs % 60) };
        f.text((404.0, 50.0, 380.0, 48.0), &info, TEXT, ink(0.85), 2);
        for s in 0..SCENES {
            let used = self.p.scene_used(s);
            let label = if used { format!("SCENE {}", SCENE_LETTERS[s]) } else { format!("{} EMPTY", SCENE_LETTERS[s]) };
            f.button(Id::Scene(s as u8), (s as f32 * 131.0, 100.0, 129.0, 48.0), &label, s == self.p.scene as usize, None);
        }
        // the arrangement: six tiles to a page
        let n = self.p.blocks.len();
        let pages = (n / 6) + 1;
        let page = self.blk_page.min(pages - 1);
        if page > 0 { f.button(Id::PagePrev, (0.0, 152.0, 48.0, 74.0), "<", false, None) } else { f.ghost((0.0, 152.0, 48.0, 74.0), "<") }
        if page + 1 < pages { f.button(Id::PageNext, (736.0, 152.0, 48.0, 74.0), ">", false, None) } else { f.ghost((736.0, 152.0, 48.0, 74.0), ">") }
        let playing = if self.running() && self.sh.song_mode.load(Relaxed) { self.sh.pos_block.load(Relaxed) } else { -1 };
        for slot in 0..6 {
            let i = page * 6 + slot;
            let r = (50.0 + slot as f32 * 114.0, 152.0, 112.0, 74.0);
            if i < n {
                let b = self.p.blocks[i];
                let sel = i == self.sel_block;
                let c = TRACK_RGB[(b.scene as usize) % TRACKS];
                f.rect(r, if sel { rgb(c, 0.95) } else { rgb(c, 0.18) }, if playing == i as i32 { accent(1.0) } else { rgb(c, if sel { 1.0 } else { 0.7 }) }, 5.0);
                let tc = if sel { paper(1.0) } else { ink(0.95) };
                f.text((r.0, r.1 + 4.0, r.2, 22.0), LABELS[b.label as usize % LABELS.len()], TEXT, tc, 1);
                f.text((r.0, r.1 + 26.0, r.2, 22.0), &format!("{} x{}", SCENE_LETTERS[b.scene as usize % SCENES], b.repeats), TEXT, tc, 1);
                let flags = format!("{}{}", if b.fill { "FILL " } else { "" }, if b.riser { "RISE" } else { "" });
                f.text((r.0, r.1 + 48.0, r.2, 22.0), &flags, TEXT, tc, 1);
                if playing == i as i32 { f.rect((r.0 - 2.0, r.1 - 2.0, r.2 + 4.0, r.3 + 4.0), NOPAINT, accent(1.0), 6.0) }
                f.widgets.push(Wid { r, id: Id::Tile(i as u8) });
            } else if i == n && n < MAX_BLOCKS {
                f.button(Id::AddBlock, r, "+ ADD", false, None);
            } else {
                f.rect(r, ink(0.02), ink(0.08), 5.0);
            }
        }
        let have = self.sel_block < n;
        let tools = ["< EARLIER", "LATER >", "REPEAT -", "REPEAT +", "COPY", "DELETE", "SCENE", "LABEL"];
        let ids = [Id::MoveL, Id::MoveR, Id::RepDown, Id::RepUp, Id::Dup, Id::Del, Id::BlockScene, Id::BlockLabel];
        for (k, (name, id)) in tools.iter().zip(ids).enumerate() {
            let r = (k as f32 * 98.0, 228.0, 96.0, 48.0);
            if have { f.button(id, r, name, false, None) } else { f.ghost(r, name) }
        }
        let (fill, riser) = if have { (self.p.blocks[self.sel_block].fill, self.p.blocks[self.sel_block].riser) } else { (false, false) };
        if have {
            f.button(Id::Fill, (0.0, 278.0, 100.0, 48.0), "FILL", fill, None);
            f.button(Id::Riser, (102.0, 278.0, 100.0, 48.0), "RISER", riser, None);
        } else {
            f.ghost((0.0, 278.0, 100.0, 48.0), "FILL");
            f.ghost((102.0, 278.0, 100.0, 48.0), "RISER");
        }
        let scene = if have { self.p.blocks[self.sel_block].scene as usize } else { self.p.scene as usize };
        for t in 0..TRACKS {
            let r = (206.0 + t as f32 * 96.0, 278.0, 94.0, 48.0);
            let plays = self.p.scene_mutes[scene] >> t & 1 == 0;
            let has = !self.p.clip(scene, t).is_empty();
            let label = if has { TRACK_NAMES[t].to_string() } else { format!("{} -", TRACK_NAMES[t]) };
            f.button(Id::Who(t as u8), r, &label, plays && has, Some(TRACK_RGB[t]));
        }
    }

    // ------------------------------------------------------------------ MIX

    fn mix_view(&self, f: &mut Frame) {
        let solo = self.p.solo.iter().any(|s| *s);
        for t in 0..TRACKS {
            let x = t as f32 * 78.0;
            let c = TRACK_RGB[t];
            f.text((x, 50.0, 76.0, 22.0), TRACK_NAMES[t], TEXT, rgb(c, 1.0), 1);
            let fr = (x + 6.0, 74.0, 52.0, 112.0);
            f.widgets.push(Wid { r: fr, id: Id::Fader(t as u8) });
            f.rect(fr, ink(0.06), ink(0.35), 4.0);
            let v = self.p.level[t];
            let audible = !self.p.mute[t] && (!solo || self.p.solo[t]);
            f.rect((fr.0 + 1.0, fr.1 + fr.3 * (1.0 - v), fr.2 - 2.0, fr.3 * v), rgb(c, if audible { 0.9 } else { 0.25 }), NOPAINT, 3.0);
            // the meter: what the engine really plays
            let m = self.sh.meters[t].get().clamp(0.0, 1.0).sqrt();
            f.rect((x + 62.0, fr.1 + fr.3 * (1.0 - m), 8.0, fr.3 * m), ink(0.8), NOPAINT, 2.0);
            f.text((x, 188.0, 76.0, 22.0), &format!("{:.0}", v * 100.0), TEXT, ink(0.9), 1);
            f.button(Id::Mute(t as u8), (x + 2.0, 212.0, 72.0, 48.0), "MUTE", self.p.mute[t], Some(c));
            f.button(Id::Solo(t as u8), (x + 2.0, 262.0, 72.0, 48.0), "SOLO", self.p.solo[t], Some(c));
        }
        let names = ["SPACE", "GRIT", "SWEEP", "VOLUME"];
        let hints = ["ROOM", "DIRT", "LOW - HIGH", ""];
        for m in 0..4 {
            let x = 468.0 + m as f32 * 79.0;
            f.text((x, 50.0, 78.0, 22.0), names[m], TEXT, ink(1.0), 1);
            let fr = (x + 6.0, 74.0, 60.0, 112.0);
            f.widgets.push(Wid { r: fr, id: Id::Macro(m as u8) });
            f.rect(fr, ink(0.06), ink(0.35), 4.0);
            let v = self.p.macros[m];
            if m == 2 {
                // a centre line: the middle is "off"
                let y = fr.1 + fr.3 * (1.0 - v);
                f.rect((fr.0 + 1.0, y.min(fr.1 + fr.3 * 0.5), fr.2 - 2.0, (y - (fr.1 + fr.3 * 0.5)).abs().max(2.0)), accent(0.9), NOPAINT, 3.0);
                f.rect((fr.0, fr.1 + fr.3 * 0.5 - 1.0, fr.2, 2.0), ink(0.8), NOPAINT, 0.0);
            } else {
                f.rect((fr.0 + 1.0, fr.1 + fr.3 * (1.0 - v), fr.2 - 2.0, fr.3 * v), accent(0.9), NOPAINT, 3.0);
            }
            let text = if m == 2 {
                if (v - 0.5).abs() < 0.03 { "OFF".to_string() } else if v < 0.5 { format!("LOW {:.0}", (0.5 - v) * 200.0) } else { format!("HIGH {:.0}", (v - 0.5) * 200.0) }
            } else {
                format!("{:.0}", v * 100.0)
            };
            f.text((x, 188.0, 78.0, 22.0), &text, TEXT, accent(1.0), 1);
            f.text((x, 212.0, 78.0, 22.0), hints[m], TEXT, ink(0.7), 1);
        }
        let master = self.sh.meters[TRACKS].get().clamp(0.0, 1.0).sqrt();
        f.rect((468.0, 262.0, 316.0, 12.0), ink(0.08), ink(0.3), 3.0);
        f.rect((468.0, 262.0, 316.0 * master, 12.0), if master > 0.97 { rgb(REC_RED, 1.0) } else { ink(0.85) }, NOPAINT, 3.0);
        f.text((468.0, 278.0, 316.0, 22.0), "MASTER OUTPUT", TEXT, ink(0.7), 0);
    }

    // ------------------------------------------------------------------ SETUP

    fn setup_view(&self, f: &mut Frame) {
        for i in 0..12 {
            let r = ((i % 6) as f32 * 131.0, 50.0 + (i / 6) as f32 * 49.0, 129.0, 47.0);
            f.button(Id::Root(i as u8), r, &format!("KEY {}", ROOT_NAMES[i]), self.p.root as usize == i, None);
        }
        for i in 0..6 {
            f.button(Id::ScaleSel(i as u8), (i as f32 * 131.0, 150.0, 129.0, 47.0), SCALES[i].0, self.p.scale as usize == i, None);
            f.button(Id::StyleSel(i as u8), (i as f32 * 131.0, 199.0, 129.0, 47.0), STYLES[i], self.p.style as usize == i, None);
        }
        for (k, b) in [1u8, 2, 4].iter().enumerate() {
            f.button(Id::BarsSel(*b), (k as f32 * 131.0, 248.0, 129.0, 47.0), &format!("{} BAR{}", b, if *b > 1 { "S" } else { "" }), self.p.bars == *b, None);
        }
        f.button(Id::Surprise, (400.0, 248.0, 384.0, 47.0), "SURPRISE ME", false, None);
        let key = format!("{}  \u{b7}  {}  \u{b7}  {}  \u{b7}  {} BPM", self.p.key_name(), STYLES[self.p.style as usize % 6], self.p.steps() / 16, self.p.bpm.round());
        f.text((0.0, 300.0, 784.0, 40.0), &format!("{key}   EVERY NOTE STAYS IN THE KEY"), TEXT, ink(0.85), 0);
    }

    // ------------------------------------------------------------------ FILE

    fn file_view(&self, f: &mut Frame) {
        for i in 0..STARTERS.len() {
            let r = ((i % 4) as f32 * 196.0, 50.0 + (i / 4) as f32 * 49.0, 194.0, 47.0);
            f.button(Id::Starter(i as u8), r, STARTERS[i].name, self.p.name == STARTERS[i].name, None);
        }
        for s in 0..super::files::SLOTS {
            let r = (s as f32 * 157.0, 150.0, 155.0, 48.0);
            let label = match (&self.slot_names[s], s) {
                (Some(n), 0) => format!("AUTO {}", short(n, 9)),
                (Some(n), _) => format!("{} {}", s, short(n, 11)),
                (None, 0) => "AUTO EMPTY".to_string(),
                (None, _) => format!("{s} EMPTY"),
            };
            f.button(Id::Slot(s as u8), r, &label, self.slot == s, None);
        }
        f.button(Id::Save, (0.0, 200.0, 194.0, 48.0), "SAVE", false, None);
        f.button(Id::Load, (196.0, 200.0, 194.0, 48.0), "LOAD", false, None);
        f.button(Id::Export, (392.0, 200.0, 194.0, 48.0), "EXPORT WAV", false, None);
        f.button(Id::New, (588.0, 200.0, 196.0, 48.0), "NEW", false, None);
        let song = if self.p.blocks.is_empty() { "THE LOOP, FOUR TIMES".to_string() } else { format!("THE SONG, {}:{:02}", self.p.song_seconds() as u32 / 60, self.p.song_seconds() as u32 % 60) };
        f.text((0.0, 254.0, 784.0, 22.0), &format!("PROJECT: {}   EXPORT WRITES {}", self.p.name.to_uppercase(), song), TEXT, ink(0.9), 0);
        f.text((0.0, 278.0, 784.0, 22.0), &format!("EXPORTS GO TO {}", super::export_dir().display().to_string().to_uppercase()), TEXT, ink(0.7), 0);
        if !self.last_export.is_empty() {
            f.text((0.0, 302.0, 784.0, 36.0), &self.last_export, TEXT, accent(1.0), 0);
        }
    }
}

fn short(s: &str, n: usize) -> String {
    s.chars().take(n).collect::<String>().to_uppercase()
}

/// The step where a note of degree `deg` that covers `step` starts, if any note does.
pub fn covering(clip: &Clip, step: usize, deg: i32) -> Option<usize> {
    for back in 0..=step.min(MAX_STEPS) {
        let s = step - back;
        let c = clip.cells[s];
        if c.has_degree(deg) && s + c.len.max(1) as usize > step {
            return Some(s);
        }
        if back >= 32 {
            break;
        }
    }
    None
}

/// Used by tests and the pointer code: the shared store the audio thread reads.
#[allow(dead_code)]
pub fn shared_of(app: &CairnApp) -> &Shared {
    &app.sh
}
