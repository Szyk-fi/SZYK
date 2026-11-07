//! A clip's device: the instrument it plays into (its own, or its track's) and that instrument's dials.
//!
//! Nothing here reaches into another app. An instrument publishes its dials on the note bus (`App::
//! instrument_settings`, with each dial's place on its range from `setting_shapes`) and takes edits as
//! "step dial `i` by `n` clicks". So a dial is read from what the instrument published and set by closed-loop
//! stepping: the engine says where a lane wants the dial (0..1), this module sends the clicks that move the
//! published position there, learns how far one click goes, and waits for the instrument to answer before it
//! sends more. All of it runs on the UI thread; the audio thread only evaluates the lanes
//! (`Link::dev_val`) and plays notes into the clip's instrument.

use super::ctl::Studio;
use super::model::*;
use crate::app::RowShape;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};

/// What the Studio remembers about one build of a clip that has dial lanes.
#[derive(Clone, Debug)]
pub struct DevReg {
    /// The clip's own instrument, if it has one (else the track's is used).
    pub device: Option<String>,
    /// The dial of each lane in the order the engine publishes them.
    pub labels: Vec<String>,
}

#[derive(Clone, Copy)]
struct Sent {
    frame: u64,
    before: f32,
    clicks: i32,
}

/// The closed loop's memory: how far one click moves each dial, what has been sent and not yet answered,
/// and the places a hand has asked a dial to go.
#[derive(Default)]
pub struct DevDrive {
    step: HashMap<(usize, usize), f32>,
    sent: HashMap<(usize, usize), Sent>,
    hold: HashMap<(usize, usize), u64>,
    /// (instrument slot, dial) -> (place 0..1, frame to give up at)
    pub targets: HashMap<(usize, usize), (f32, u64)>,
    /// Clicks sent so far (for the tests and the status line).
    pub clicks_sent: u64,
}

impl DevDrive {
    /// How far (0..1) one click moves a dial, as learned (None = not learned yet).
    pub fn learned_step(&self, slot: usize, index: usize) -> Option<f32> {
        self.step.get(&(slot, index)).copied()
    }
}

/// One dial of an instrument as it is published.
#[derive(Clone, Debug)]
pub struct DevRow {
    pub index: usize,
    pub label: String,
    pub value: String,
    pub shape: RowShape,
}

impl DevRow {
    /// Where the dial sits on its range (0..1); None for a row that is only text or a reading.
    pub fn frac(&self) -> Option<f32> {
        shape_frac(&self.shape)
    }
}

pub fn shape_frac(s: &RowShape) -> Option<f32> {
    match s {
        RowShape::Slider(f) => Some(f.clamp(0.0, 1.0)),
        RowShape::Toggle(b) => Some(if *b { 1.0 } else { 0.0 }),
        RowShape::Choice(i, n) => Some(*i as f32 / (*n as f32 - 1.0).max(1.0)),
        _ => None,
    }
}

impl Studio {
    // ------------------------------------------------------------ choosing

    /// The instruments a clip can play into, in slot order (the Studio itself is not one).
    pub fn device_choices(&self) -> Vec<String> {
        self.notes.instruments().into_iter().filter(|(_, n, o)| o != "studio" && !n.is_empty()).map(|(_, n, _)| n).collect()
    }

    /// The instrument clip (t, s) plays into: its own, else its track's. The flag says which.
    pub fn clip_device(&self, t: usize, s: usize) -> (Option<String>, bool) {
        let own = self.p.clip(t, s).and_then(|c| c.device.clone());
        match own {
            Some(d) => (Some(d), true),
            None => (self.p.tracks.get(t).and_then(|tr| tr.instrument.clone()).or_else(|| {
                let l = self.instrument_label(t);
                (l != "no instrument").then_some(l)
            }), false),
        }
    }

    /// Short text for the clip's device: "Plaits", "Plaits (track)", "no instrument".
    pub fn clip_device_label(&self, t: usize, s: usize) -> String {
        match self.clip_device(t, s) {
            (Some(d), true) => d,
            (Some(d), false) => format!("{d} (track)"),
            (None, _) => "no instrument".into(),
        }
    }

    /// Gives clip (t, s) an instrument of its own (None = follow the track again). One undo step.
    pub fn set_clip_device(&mut self, t: usize, s: usize, device: Option<String>) -> bool {
        match self.p.clip(t, s) {
            None => {
                self.status = "Nothing here. Make a note clip first".into();
                return false;
            }
            Some(c) if !c.is_midi() => {
                self.status = "Only a note clip plays an instrument".into();
                return false;
            }
            _ => {}
        }
        let device = device.filter(|d| self.notes.instrument_index(d).is_some());
        let changed = self.edit_clip(t, s, |c| {
            if c.device == device {
                return false;
            }
            c.device = device.clone();
            true
        });
        if changed {
            self.status = match &device {
                Some(d) => format!("This clip plays {d}"),
                None => format!("This clip follows its track: {}", self.clip_device_label(t, s)),
            };
        }
        changed
    }

    /// Steps the clip's instrument through: follow the track, then every instrument. `dir` is -1 or 1.
    pub fn step_clip_device(&mut self, t: usize, s: usize, dir: i32) -> bool {
        let choices = self.device_choices();
        let cur = self.p.clip(t, s).and_then(|c| c.device.clone());
        // Position 0 is "follow the track"; the instruments follow.
        let pos = cur.as_ref().and_then(|d| choices.iter().position(|c| c == d)).map(|i| i as i32 + 1).unwrap_or(0);
        let n = choices.len() as i32 + 1;
        let next = (pos + dir.signum()).rem_euclid(n);
        let device = if next == 0 { None } else { Some(choices[next as usize - 1].clone()) };
        self.set_clip_device(t, s, device)
    }

    // ------------------------------------------------------------- dials

    /// The dials of clip (t, s)'s instrument as published (asking keeps them coming). Empty for an audio clip,
    /// no instrument, or one that has not published yet.
    pub fn dev_rows(&self, t: usize, s: usize) -> Vec<DevRow> {
        if self.p.clip(t, s).is_some_and(|c| !c.is_midi()) {
            return Vec::new();
        }
        let Some(name) = self.clip_device(t, s).0 else { return Vec::new() };
        let Some(slot) = self.notes.instrument_index(&name) else { return Vec::new() };
        let rows = self.notes.instrument_settings(slot);
        let shapes = self.notes.instrument_shapes(slot);
        rows.into_iter().enumerate().map(|(i, r)| DevRow { index: i, label: r.label, value: r.value, shape: shapes.get(i).copied().unwrap_or(RowShape::Plain) }).collect()
    }

    /// The instrument slot of clip (t, s)'s device.
    pub fn dev_slot(&self, t: usize, s: usize) -> Option<usize> {
        let name = self.clip_device(t, s).0?;
        self.notes.instrument_index(&name)
    }

    /// Every lane the editor can show for clip (t, s): the built-in ones, the clip's instrument's dials that can
    /// be automated, and any lane the clip already has (even for a dial this instrument does not list).
    pub fn lane_targets(&self, t: usize, s: usize) -> Vec<LaneId> {
        let mut v: Vec<LaneId> = AutoParam::ALL.iter().map(|p| LaneId::builtin(*p)).collect();
        for r in self.dev_rows(t, s) {
            if r.frac().is_some() && !r.label.trim().is_empty() {
                let id = LaneId::device(r.label.trim());
                if !v.contains(&id) {
                    v.push(id);
                }
            }
        }
        if let Some(c) = self.p.clip(t, s) {
            for l in &c.auto {
                let id = l.id();
                if !v.contains(&id) {
                    v.push(id);
                }
            }
        }
        v
    }

    /// Whether lane `id` can be heard by clip (t, s): a built-in lane always; a dial lane when the instrument lists it.
    pub fn lane_is_live(&self, t: usize, s: usize, id: &LaneId) -> bool {
        id.param != AutoParam::Dev || self.dev_rows(t, s).iter().any(|r| r.label.trim() == id.dev && r.frac().is_some())
    }

    /// A hand moved dial `label` of clip (t, s)'s instrument to `frac` (0..1): the closed loop takes it there, and
    /// the move is recorded when automation recording is armed.
    pub fn set_dial(&mut self, t: usize, s: usize, label: &str, frac: f32) -> bool {
        let rows = self.dev_rows(t, s);
        let Some(slot) = self.dev_slot(t, s) else { return false };
        let Some(r) = rows.iter().find(|r| r.label.trim() == label.trim() && r.frac().is_some()) else { return false };
        let frac = frac.clamp(0.0, 1.0);
        self.dev.targets.insert((slot, r.index), (frac, self.frame_no + 120));
        // The track that plays this clip is the one whose lane records it.
        self.record_lane(t, LaneId::device(label.trim()), frac);
        true
    }

    /// Steps dial `index` (of `dev_rows`) one notch up or down (`dir` is -1 or 1): a slider by about one click,
    /// a choice to its next item, a switch to on or off. Recorded like any other dial move.
    pub fn nudge_dial(&mut self, t: usize, s: usize, index: usize, dir: i32) {
        let rows = self.dev_rows(t, s);
        let Some(r) = rows.get(index) else { return };
        let Some(f) = r.frac() else { return };
        let Some(slot) = self.dev_slot(t, s) else { return };
        let want = match r.shape {
            RowShape::Slider(_) => f + dir.signum() as f32 * self.dev.learned_step(slot, index).unwrap_or(0.02).max(0.01),
            RowShape::Toggle(_) => {
                if dir > 0 {
                    1.0
                } else {
                    0.0
                }
            }
            RowShape::Choice(i, n) => (i as i32 + dir.signum()).clamp(0, n as i32 - 1) as f32 / (n as f32 - 1.0).max(1.0),
            _ => return,
        };
        let label = r.label.clone();
        self.set_dial(t, s, &label, want);
    }

    // ------------------------------------------------------ lane point edits

    /// Puts a breakpoint on lane `id` of clip (t, s) without making an undo step (the caller's `begin_edit` did).
    pub fn lane_put(&mut self, t: usize, s: usize, id: &LaneId, beat: f64, value: f32) -> Option<usize> {
        let c = self.p.clip_mut(t, s)?;
        let len = c.len_beats();
        let i = c.lane_id_mut(id).insert(beat, value, len);
        c.prune_lanes();
        if i.is_some() {
            self.sync_slot(t, s);
        }
        i
    }

    /// Moves breakpoint `i` of lane `id` (no undo step of its own: a drag's `begin_edit` covers it).
    pub fn lane_move(&mut self, t: usize, s: usize, id: &LaneId, i: usize, beat: f64, value: f32) {
        let Some(c) = self.p.clip_mut(t, s) else { return };
        let len = c.len_beats();
        if let Some(l) = c.auto.iter_mut().find(|l| l.param == id.param && l.dev == id.dev) {
            l.move_point(i, beat, value, len);
            self.sync_slot(t, s);
        }
    }

    // ------------------------------------------------------- the closed loop

    /// Once a frame: the playing clips' dial lanes and any dial a hand is holding are steered to where they
    /// should be.
    pub fn drive_devices(&mut self) {
        self.frame_no += 1;
        for t in 0..TRACKS {
            let serial = self.link.dev_serial[t].load(Ordering::Relaxed);
            if serial == 0 {
                continue;
            }
            let Some(reg) = self.dev_reg.borrow().get(&serial).cloned() else { continue };
            let Some(name) = reg.device.clone().or_else(|| self.p.tracks[t].instrument.clone()) else { continue };
            let Some(slot) = self.notes.instrument_index(&name) else { continue };
            let rows = self.notes.instrument_settings(slot);
            let shapes = self.notes.instrument_shapes(slot);
            for (k, label) in reg.labels.iter().enumerate() {
                let Some(i) = rows.iter().position(|r| r.label.trim() == label.trim()) else { continue };
                let Some(shape) = shapes.get(i).copied() else { continue };
                let want = self.link.dev_val[t][k].get();
                self.steer(slot, i, shape, want);
            }
        }
        let keys: Vec<((usize, usize), (f32, u64))> = self.dev.targets.iter().map(|(k, v)| (*k, *v)).collect();
        for (key, (want, until)) in keys {
            let shape = self.notes.instrument_shapes(key.0).get(key.1).copied();
            let arrived = shape.and_then(|s| shape_frac(&s)).is_some_and(|f| (f - want).abs() < 0.012);
            if self.frame_no > until || arrived || shape.is_none() {
                self.dev.targets.remove(&key);
            }
            if let Some(shape) = shape {
                self.steer(key.0, key.1, shape, want);
            }
        }
    }

    /// One step of the loop for dial (slot, index) toward `want` (0..1).
    fn steer(&mut self, slot: usize, index: usize, shape: RowShape, want: f32) {
        let Some(now) = shape_frac(&shape) else { return };
        let key = (slot, index);
        let frame = self.frame_no;
        // `base` is where the dial is believed to be: what it published, or (once a click's size is known and the
        // answer to the last batch has not come yet) where that batch will put it. Not waiting for the answer is what
        // keeps a fast lane from lagging a frame or two behind.
        let mut base = now;
        let mut carry: Option<Sent> = None;
        if let Some(s) = self.dev.sent.get(&key).copied() {
            if (now - s.before).abs() > 1e-6 {
                // The instrument answered: learn how far one click goes (not at the ends of the range, where it stops short).
                if matches!(shape, RowShape::Slider(_)) && now > 0.002 && now < 0.998 {
                    let per = (now - s.before).abs() / s.clicks.unsigned_abs().max(1) as f32;
                    self.dev.step.insert(key, per.clamp(1e-4, 0.5));
                }
                self.dev.sent.remove(&key);
            } else if frame.saturating_sub(s.frame) > 8 {
                // No answer (the dial is at its end, or read-only): leave it alone for a while.
                self.dev.sent.remove(&key);
                self.dev.hold.insert(key, frame + 40);
                return;
            } else if let (RowShape::Slider(_), Some(step)) = (shape, self.dev.step.get(&key).copied()) {
                let est = s.before + s.clicks as f32 * step;
                if est <= 0.001 || est >= 0.999 {
                    return;
                }
                base = est;
                carry = Some(s);
            } else {
                return;
            }
        }
        if self.dev.hold.get(&key).is_some_and(|h| *h > frame) {
            return;
        }
        let clicks = match shape {
            RowShape::Slider(_) => {
                let step = self.dev.step.get(&key).copied().unwrap_or(0.02);
                let err = want - base;
                if err.abs() < (step * 0.5).max(0.003) {
                    return;
                }
                let n = (err / step).round() as i32;
                (if n == 0 { err.signum() as i32 } else { n }).clamp(-48, 48)
            }
            RowShape::Choice(i, n) => (want * (n as f32 - 1.0).max(1.0)).round() as i32 - i as i32,
            RowShape::Toggle(on) => {
                if (want >= 0.5) == on {
                    return;
                }
                1
            }
            _ => return,
        };
        if clicks == 0 {
            return;
        }
        self.notes.adjust_instrument_setting(slot, index, clicks);
        match carry {
            Some(s) => {
                self.dev.sent.insert(key, Sent { frame: s.frame, before: s.before, clicks: s.clicks + clicks });
            }
            None => {
                self.dev.sent.insert(key, Sent { frame, before: now, clicks });
            }
        }
        self.dev.clicks_sent += 1;
    }
}

// ------------------------------------------------------------------- pictures

fn icons() -> &'static HashMap<String, PathBuf> {
    static M: OnceLock<HashMap<String, PathBuf>> = OnceLock::new();
    M.get_or_init(|| {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        crate::manifest::discover(dir).into_iter().filter_map(|m| m.icon_file().map(|f| (m.id.clone(), f))).collect()
    })
}

fn pictures() -> &'static Mutex<Vec<PathBuf>> {
    static P: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(Vec::new()))
}

/// The id (1, 2, ...) of the picture of instrument `name`: its app's manifest `icon`. None for an app without one
/// (the header then draws the neutral ring and the app's initial, as the launcher does).
pub fn picture_id(st: &Studio, name: &str) -> Option<u32> {
    let owner = st.notes.instruments().into_iter().find(|(_, n, _)| n == name).map(|(_, _, o)| o)?;
    let file = icons().get(&owner)?.clone();
    let mut list = pictures().lock().ok()?;
    let i = list.iter().position(|p| *p == file).unwrap_or_else(|| {
        list.push(file);
        list.len() - 1
    });
    Some(i as u32 + 1)
}

/// The picture file for a picture id from `picture_id` (the shell loads it).
pub fn picture_path(id: u32) -> Option<PathBuf> {
    pictures().lock().ok()?.get((id as usize).checked_sub(1)?).cloned()
}


#[cfg(test)]
mod tests;
