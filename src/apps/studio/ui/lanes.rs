//! The automation editor: a breakpoint editor for one lane of the clip. Tap an empty place to add a point, drag a
//! point to move it, tap a point to take it away. Points snap to a grid in time; the line between two points is
//! linear, a hold (step) or smooth. The same actions are on the pads and the D-pad.

use super::*;

/// Where the editor draws (panel units); the value axis labels sit to its left.
pub const CANVAS: R = (34.0, 120.0, 570.0, 140.0);
/// The velocity lane under the piano roll.
pub const VEL_R: R = (ROLL_X, 258.0, ROLL_W, 40.0);
/// Zoom steps of one lane: the whole clip, then 1/2, 1/4, 1/8 of it.
pub const ZOOMS: [u32; 4] = [1, 2, 4, 8];
/// Grid choices: label and size in beats (a negative size is one bar).
pub const SNAPS: [(&str, f64); 5] = [("OFF", 0.0), ("1/16", 0.25), ("1/8", 0.5), ("BEAT", 1.0), ("BAR", -1.0)];
/// How many cycles a preset makes; the same preset tapped again takes the next.
pub const CYCLES: [u32; 4] = [1, 2, 4, 8];
/// A point is grabbed within this many panel units of the finger.
const GRAB: f32 = 20.0;

pub struct LaneEd {
    /// The point last added or dragged (the CURVE and DEL buttons work on it).
    pub sel: Option<usize>,
    /// Index into `SNAPS`.
    pub snap: u8,
    /// The place the pads and D-pad add a point at (clip beats).
    pub cursor: f64,
    /// The preset last applied and its index into `CYCLES`.
    pub preset: Option<u8>,
    pub cycles: u8,
    pub seed: u64,
    /// (lane, zoom index, first beat shown) of each lane that has been zoomed.
    views: Vec<(LaneId, u8, f64)>,
}

impl Default for LaneEd {
    fn default() -> Self {
        LaneEd { sel: None, snap: 1, cursor: 0.0, preset: None, cycles: 0, seed: 1, views: Vec::new() }
    }
}

impl LaneEd {
    pub fn reset(&mut self) {
        self.sel = None;
        self.cursor = 0.0;
        self.preset = None;
        self.cycles = 0;
    }

    pub fn zoom_of(&self, id: &LaneId) -> (u8, f64) {
        self.views.iter().find(|v| v.0 == *id).map(|v| (v.1, v.2)).unwrap_or((0, 0.0))
    }

    fn set_view(&mut self, id: &LaneId, zoom: u8, first: f64) {
        match self.views.iter_mut().find(|v| v.0 == *id) {
            Some(v) => {
                v.1 = zoom;
                v.2 = first;
            }
            None => {
                if self.views.len() >= MAX_LANES * 2 {
                    self.views.remove(0);
                }
                self.views.push((id.clone(), zoom, first));
            }
        }
    }
}

/// The editor's mapping between clip beats / lane values and panel units.
#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub r: R,
    pub len: f64,
    pub b0: f64,
    pub span: f64,
    pub lo: f32,
    pub hi: f32,
}

impl Geo {
    pub fn x(&self, beat: f64) -> f32 {
        self.r.0 + ((beat - self.b0) / self.span) as f32 * self.r.2
    }
    pub fn beat(&self, x: f32) -> f64 {
        self.b0 + ((x - self.r.0) / self.r.2) as f64 * self.span
    }
    pub fn y(&self, v: f32) -> f32 {
        let f = ((v - self.lo) / (self.hi - self.lo)).clamp(0.0, 1.0);
        self.r.1 + self.r.3 - 8.0 - f * (self.r.3 - 16.0)
    }
    pub fn val(&self, y: f32) -> f32 {
        let f = (1.0 - (y - self.r.1 - 8.0) / (self.r.3 - 16.0)).clamp(0.0, 1.0);
        self.lo + f * (self.hi - self.lo)
    }
}

/// The geometry for the lane the editor shows on the selected clip.
pub fn geo(st: &Studio, ed: &LaneEd) -> Option<Geo> {
    let c = st.p.clip(st.sel.0, st.sel.1)?;
    let len = c.len_beats();
    if len <= 0.0 {
        return None;
    }
    let (zi, first) = ed.zoom_of(&st.auto_id);
    let span = len / ZOOMS[(zi as usize).min(3)] as f64;
    let (lo, hi) = st.auto_id.range();
    Some(Geo { r: CANVAS, len, b0: first.clamp(0.0, (len - span).max(0.0)), span, lo, hi })
}

/// The grid step in beats (None = off).
pub fn snap_step(st: &Studio, ed: &LaneEd) -> Option<f64> {
    match SNAPS[(ed.snap as usize) % SNAPS.len()].1 {
        s if s < 0.0 => Some(st.p.bar()),
        s if s > 0.0 => Some(s),
        _ => None,
    }
}

fn snap_beat(st: &Studio, ed: &LaneEd, beat: f64, len: f64) -> f64 {
    let b = match snap_step(st, ed) {
        Some(s) => (beat / s).round() * s,
        None => beat,
    };
    b.clamp(0.0, len)
}

/// Values stick to the ends of the range and to the middle of a bipolar one.
fn snap_val(g: &Geo, v: f32) -> f32 {
    let w = (g.hi - g.lo) * 0.025;
    if (v - g.lo).abs() < w {
        g.lo
    } else if (v - g.hi).abs() < w {
        g.hi
    } else if g.lo < 0.0 && v.abs() < w {
        0.0
    } else {
        v
    }
}

/// A lane value as the readout shows it.
pub fn fmt_val(id: &LaneId, v: f32) -> String {
    match id.param {
        AutoParam::Vol => format!("{v:.2}"),
        AutoParam::Pan => {
            if v.abs() < 0.01 {
                "C".into()
            } else if v < 0.0 {
                format!("L{:.0}", -v * 100.0)
            } else {
                format!("R{:.0}", v * 100.0)
            }
        }
        _ => format!("{:.0}%", v * 100.0),
    }
}

/// A sensible value for a point added with no finger: where the control sits now.
fn lane_default(st: &Studio, t: usize, s: usize, id: &LaneId) -> f32 {
    let tr = &st.p.tracks[t];
    match id.param {
        AutoParam::Vol => tr.vol,
        AutoParam::Pan => tr.pan,
        AutoParam::SendA => tr.send_a,
        AutoParam::SendB => tr.send_b,
        AutoParam::Mod(_) => 0.5,
        AutoParam::Dev => st.dev_rows(t, s).iter().find(|r| r.label.trim() == id.dev).and_then(|r| r.frac()).unwrap_or(0.5),
    }
}

impl Ui {
    // ------------------------------------------------------------ pointer

    pub(super) fn edit_press(&mut self, st: &mut Studio, _r: R, x: f32, y: f32) {
        let (t, s) = st.sel;
        let id = st.auto_id.clone();
        let Some(g) = geo(st, &self.lane_ed) else { return };
        let near = st
            .p
            .clip(t, s)
            .and_then(|c| c.lane_id(&id))
            .and_then(|l| {
                l.points
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let (dx, dy) = (g.x(p.0) - x, g.y(p.1) - y);
                        (i, dx * dx + dy * dy)
                    })
                    .filter(|(_, d)| *d <= GRAB * GRAB)
                    .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            })
            .map(|(i, _)| i);
        match near {
            Some(i) => {
                self.lane_ed.sel = Some(i);
                self.g = G::Pt { i, began: false, moved: false, hit: true, x0: x, y0: y };
            }
            None => {
                let beat = snap_beat(st, &self.lane_ed, g.beat(x), g.len);
                let v = snap_val(&g, g.val(y));
                st.begin_edit();
                match st.lane_put(t, s, &id, beat, v) {
                    Some(i) => {
                        self.lane_ed.sel = Some(i);
                        self.lane_ed.cursor = beat;
                        self.g = G::Pt { i, began: true, moved: false, hit: false, x0: x, y0: y };
                    }
                    None => {
                        st.end_edit(false);
                        st.status = "That lane holds no more points".into();
                    }
                }
            }
        }
    }

    pub(super) fn lane_drag(&mut self, st: &mut Studio, x: f32, y: f32) {
        let G::Pt { i, began, hit, x0, y0, .. } = self.g else { return };
        if hit && !began && (x - x0).abs() < 6.0 && (y - y0).abs() < 6.0 {
            return;
        }
        let (t, s) = st.sel;
        let id = st.auto_id.clone();
        let Some(g) = geo(st, &self.lane_ed) else { return };
        let beat = snap_beat(st, &self.lane_ed, g.beat(x), g.len);
        let v = snap_val(&g, g.val(y));
        if !began {
            st.begin_edit();
        }
        st.lane_move(t, s, &id, i, beat, v);
        self.lane_ed.cursor = beat;
        self.g = G::Pt { i, began: true, moved: true, hit, x0, y0 };
    }

    pub(super) fn lane_release(&mut self, st: &mut Studio) {
        let G::Pt { i, began, moved, hit, .. } = self.g else { return };
        if hit && !moved {
            // A tap on a point takes it away.
            let (t, s) = st.sel;
            let id = st.auto_id.clone();
            if st.lane_remove_point(t, s, &id, i) {
                st.status = "Point deleted".into();
            }
            self.lane_ed.sel = None;
        } else {
            st.end_edit(began);
        }
    }

    // ------------------------------------------------------------ velocity

    pub(super) fn vel_press(&mut self, st: &mut Studio, r: R, x: f32, y: f32) {
        let (t, s) = st.sel;
        let ppb = r.2 as f64 / ROLL_SPAN;
        let Some(m) = st.p.clip(t, s).and_then(|c| c.as_midi()) else { return };
        let b0 = self.roll_beat;
        let pick = m
            .notes
            .iter()
            .filter(|n| n.start >= b0 - 1e-9 && n.start < b0 + ROLL_SPAN)
            .map(|n| ((r.0 + ((n.start - b0) * ppb) as f32 - x).abs(), (n.key as i32 - self.cur_pitch as i32).abs(), *n))
            .filter(|(d, _, _)| *d <= 14.0)
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)))
            .map(|(_, _, n)| n);
        let Some(n) = pick else { return };
        self.sel_note = Some((n.start, n.key));
        self.cur_pitch = n.key;
        self.g = G::Vel { start: n.start, key: n.key, began: false };
        self.vel_drag(st, y);
    }

    pub(super) fn vel_drag(&mut self, st: &mut Studio, y: f32) {
        let G::Vel { start, key, began } = self.g else { return };
        let f = (1.0 - (y - VEL_R.1 - 2.0) / (VEL_R.3 - 4.0)).clamp(0.0, 1.0);
        let v = (1.0 + f * 126.0).round() as u8;
        let (t, s) = st.sel;
        let cur = st.p.clip(t, s).and_then(|c| c.as_midi()).and_then(|m| m.note_at(start, key).map(|i| m.notes[i].vel));
        if cur.is_none() || cur == Some(v) {
            self.vel = v;
            return;
        }
        if !began {
            st.begin_edit();
        }
        if let Some(m) = st.p.clip_mut(t, s).and_then(|c| c.as_midi_mut()) {
            if let Some(i) = m.note_at(start, key) {
                m.notes[i].vel = v;
            }
        }
        st.dirty = true;
        st.sync_slot(t, s);
        self.vel = v;
        self.g = G::Vel { start, key, began: true };
    }

    // ------------------------------------------------------------ actions

    /// The lane stepper: the next lane (built-in, then the instrument's dials).
    pub(super) fn lane_pick(&mut self, st: &mut Studio, d: i32) {
        let (t, s) = st.sel;
        let v = st.lane_targets(t, s);
        let i = v.iter().position(|x| *x == st.auto_id).unwrap_or(0) as i32;
        st.auto_id = v[(i + d).rem_euclid(v.len() as i32) as usize].clone();
        self.lane_ed.sel = None;
        self.lane_ed.cursor = 0.0;
        if !st.lane_is_live(t, s, &st.auto_id) {
            st.status = format!("{} is not a dial of this clip's instrument now: its lane is kept but silent", st.auto_id.label());
        }
    }

    pub(super) fn lane_snap(&mut self, d: i32) {
        self.lane_ed.snap = (self.lane_ed.snap as i32 + d).rem_euclid(SNAPS.len() as i32) as u8;
    }

    pub(super) fn lane_zoom(&mut self, st: &Studio, d: i32) {
        let Some(g) = geo(st, &self.lane_ed) else { return };
        let id = st.auto_id.clone();
        let (zi, _) = self.lane_ed.zoom_of(&id);
        let nz = (zi as i32 + d).clamp(0, ZOOMS.len() as i32 - 1) as u8;
        let span = g.len / ZOOMS[nz as usize] as f64;
        let centre = g.b0 + g.span / 2.0;
        self.lane_ed.set_view(&id, nz, (centre - span / 2.0).clamp(0.0, (g.len - span).max(0.0)));
    }

    pub(super) fn lane_scroll(&mut self, st: &Studio, d: i32) {
        let Some(g) = geo(st, &self.lane_ed) else { return };
        let id = st.auto_id.clone();
        let (zi, _) = self.lane_ed.zoom_of(&id);
        let first = (g.b0 + d as f64 * g.span / 2.0).clamp(0.0, (g.len - g.span).max(0.0));
        self.lane_ed.set_view(&id, zi, first);
    }

    /// Scrolls the lane so `beat` shows.
    fn lane_show(&mut self, st: &Studio, beat: f64) {
        let Some(g) = geo(st, &self.lane_ed) else { return };
        let id = st.auto_id.clone();
        let (zi, _) = self.lane_ed.zoom_of(&id);
        if beat < g.b0 {
            self.lane_ed.set_view(&id, zi, beat.max(0.0));
        } else if beat > g.b0 + g.span {
            self.lane_ed.set_view(&id, zi, (beat - g.span).clamp(0.0, (g.len - g.span).max(0.0)));
        }
    }

    pub(super) fn lane_curve(&mut self, st: &mut Studio) {
        let (t, s) = st.sel;
        let id = st.auto_id.clone();
        let Some(l) = st.p.clip(t, s).and_then(|c| c.lane_id(&id)) else {
            st.status = "No points on this lane yet. Tap the editor to add some".into();
            return;
        };
        let n = l.points.len();
        match self.lane_ed.sel.filter(|i| *i < n) {
            Some(i) => {
                let c = l.curve_at(i).next();
                st.lane_set_curve(t, s, &id, i, c);
                st.status = format!("Point {} runs {} to the next", i + 1, c.label());
            }
            None => {
                let c = l.curve_at(0).next();
                st.edit_clip(t, s, |cl| match cl.auto.iter_mut().find(|l| l.param == id.param && l.dev == id.dev) {
                    Some(l) => {
                        let mut ch = false;
                        for i in 0..l.points.len() {
                            ch |= l.set_curve(i, c);
                        }
                        ch
                    }
                    None => false,
                });
                st.status = format!("Every segment is {} now. Drag a point to shape just one", c.label());
            }
        }
    }

    pub(super) fn lane_delete(&mut self, st: &mut Studio) {
        let (t, s) = st.sel;
        let id = st.auto_id.clone();
        match self.lane_ed.sel {
            Some(i) => {
                if st.lane_remove_point(t, s, &id, i) {
                    st.status = "Point deleted".into();
                }
                self.lane_ed.sel = None;
            }
            None => st.status = "Select a point first (drag it), or tap it to delete".into(),
        }
    }

    /// Adds a point at the cursor, at the line's value there (else where the control sits now).
    pub(super) fn lane_add(&mut self, st: &mut Studio) {
        let (t, s) = st.sel;
        let id = st.auto_id.clone();
        let Some(g) = geo(st, &self.lane_ed) else { return };
        let beat = snap_beat(st, &self.lane_ed, self.lane_ed.cursor, g.len);
        let v = st.p.clip(t, s).and_then(|c| c.lane_id(&id)).and_then(|l| l.value_at(beat)).unwrap_or_else(|| lane_default(st, t, s, &id));
        let mut idx = None;
        let len = g.len;
        st.edit_clip(t, s, |c| {
            idx = c.lane_id_mut(&id).insert(beat, v, len);
            c.prune_lanes();
            idx.is_some()
        });
        self.lane_ed.sel = idx;
        if idx.is_none() {
            st.status = "That lane holds no more points".into();
        }
    }

    pub(super) fn lane_preset_pick(&mut self, st: &mut Studio, n: usize) {
        let Some(p) = Preset::ALL.get(n).copied() else { return };
        let (t, s) = st.sel;
        let id = st.auto_id.clone();
        if self.lane_ed.preset == Some(n as u8) {
            self.lane_ed.cycles = (self.lane_ed.cycles + 1) % CYCLES.len() as u8;
        } else {
            self.lane_ed.cycles = 0;
        }
        self.lane_ed.preset = Some(n as u8);
        self.lane_ed.seed = self.lane_ed.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        st.lane_preset(t, s, &id, p, CYCLES[self.lane_ed.cycles as usize], self.lane_ed.seed);
        self.lane_ed.sel = None;
    }

    /// D-pad on the AUTO page. With a point selected, left and right move it in time and up and down in value;
    /// otherwise left and right move the cursor and up and down pick the lane.
    pub fn lane_nudge(&mut self, st: &mut Studio, dx: i32, dy: i32) {
        let (t, s) = st.sel;
        let id = st.auto_id.clone();
        let Some(g) = geo(st, &self.lane_ed) else { return };
        let step = snap_step(st, &self.lane_ed).unwrap_or(0.25);
        let sel = self.lane_ed.sel.filter(|i| st.p.clip(t, s).and_then(|c| c.lane_id(&id)).is_some_and(|l| *i < l.points.len()));
        match sel {
            Some(i) => {
                let Some((b, v)) = st.p.clip(t, s).and_then(|c| c.lane_id(&id)).map(|l| l.points[i]) else { return };
                let nb = (b + dx.signum() as f64 * step).clamp(0.0, g.len);
                let nv = v - dy.signum() as f32 * (g.hi - g.lo) / 32.0;
                let len = g.len;
                st.edit_clip(t, s, |c| match c.auto.iter_mut().find(|l| l.param == id.param && l.dev == id.dev) {
                    Some(l) => {
                        l.move_point(i, nb, nv, len);
                        true
                    }
                    None => false,
                });
                self.lane_ed.cursor = nb;
                self.lane_show(st, nb);
            }
            None => {
                if dx != 0 {
                    self.lane_ed.cursor = (self.lane_ed.cursor + dx.signum() as f64 * step).clamp(0.0, g.len);
                    let c = self.lane_ed.cursor;
                    self.lane_show(st, c);
                }
                if dy != 0 {
                    self.lane_pick(st, dy.signum());
                }
            }
        }
    }
}
