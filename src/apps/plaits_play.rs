//! Plaits' play layer: everything that turns the device's surfaces into
//! one playable instrument, kept apart from the Plaits menu/engine code
//! (plaits.rs) so it can be tested on its own.
//!
//! - **Pad layers**: Notes (in key) and Chords (a chord per pad, built
//!   from the key) are Plaits' own; Controls and Moments come from the
//!   shared play kit (src/play_kit.rs).
//! - **Voices**: one allocator for every note source -- pads, a MIDI
//!   keyboard (real note numbers + velocity) and the right hand as a
//!   theremin -- so they all play the same 16-voice Plaits engine.
//! - **Expression**: joystick, two depth sensors, velocity, pitch bend,
//!   mod wheel, aftertouch and an audio-input envelope follower, each
//!   routed to a Plaits control (`Target`). Values are offsets on top of
//!   the knob settings, never overwriting them.
//! - **Moments**: the whole-sound format the kit saves for Plaits
//!   (`saves/plaits/moments.json` in the sim).

use crate::app::assign::{AssignView, Cmd, Curve, Slot as AsgSlot, Source, SlotView, SourceView, Table, TargetView, N_SOURCES, SOURCES};
use crate::app::music_scales::SCALE_TYPES;
use crate::app::Input;

/// Where an expression source is routed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Off,
    Harmonics,
    Timbre,
    Morph,
    Decay,
    Colour,
    Pitch,
}

pub const TARGETS: [Target; 7] = [Target::Off, Target::Harmonics, Target::Timbre, Target::Morph, Target::Decay, Target::Colour, Target::Pitch];

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Target::Off => "Off",
            Target::Harmonics => "Harmonics",
            Target::Timbre => "Timbre",
            Target::Morph => "Morph",
            Target::Decay => "Decay",
            Target::Colour => "Colour",
            Target::Pitch => "Pitch",
        }
    }
    pub fn cycle(self, step: i32) -> Target {
        let i = TARGETS.iter().position(|t| *t == self).unwrap_or(0) as i32;
        TARGETS[(i + step).rem_euclid(TARGETS.len() as i32) as usize]
    }
    /// Index into `Perf::offsets` (H, T, M, D, Colour, Pitch).
    fn slot(self) -> Option<usize> {
        match self {
            Target::Off => None,
            Target::Harmonics => Some(0),
            Target::Timbre => Some(1),
            Target::Morph => Some(2),
            Target::Decay => Some(3),
            Target::Colour => Some(4),
            Target::Pitch => Some(5),
        }
    }
}

/// How each surface is routed. Defaults are chosen so a first-time
/// player gets something musical from every surface without opening
/// a menu.
#[derive(Clone, Copy, Debug)]
pub struct ExprSettings {
    pub stick_x: Target,
    pub stick_y: Target,
    pub hand_l: Target,
    pub hand_r: Target,
    /// Right hand plays a note by itself when nothing else is held.
    pub theremin: bool,
    /// Semitones the right hand spans (bend or theremin range).
    pub hand_range: i32,
    /// Semitones of MIDI pitch bend.
    pub bend_range: i32,
    /// Harder velocity opens the low-pass gate (brighter), like an accent.
    pub vel_colour: bool,
    pub mod_wheel: Target,
    pub aftertouch: Target,
    pub audio_in: Target,
    /// Chords layer stacks a 7th on top.
    pub sevenths: bool,
    /// The ASSIGN sheet's extras for the six surfaces (`LANES` order): a second target, how far each target is
    /// pushed (a fraction of its range at full travel; negative inverts) and the surface's curve. The defaults are
    /// the amounts the surfaces always had (`DEFAULT_AMOUNT`), so nothing sounds different until the sheet is used.
    pub second: [Target; 6],
    pub amount: [[f32; 2]; 6],
    pub curve: [Curve; 6],
}

/// The surfaces the sheet routes in Plaits, in `ExprSettings` order.
pub const LANES: [Source; 6] = [Source::StickX, Source::StickY, Source::HandL, Source::HandR, Source::ModWheel, Source::Aftertouch];
/// How far each surface pushed its target before the sheet existed.
pub const DEFAULT_AMOUNT: [f32; 6] = [0.5, 0.5, 0.6, 0.6, 0.5, 0.5];
/// The parameters the sheet lists, in order (sheet control index = position): the play-kit control behind each
/// (None for pitch, which has no dial).
pub const SHEET_TARGETS: [(Target, Option<usize>); 6] = [
    (Target::Harmonics, Some(0)),
    (Target::Timbre, Some(1)),
    (Target::Morph, Some(2)),
    (Target::Decay, Some(3)),
    (Target::Colour, Some(7)),
    (Target::Pitch, None),
];

impl ExprSettings {
    /// The first target of lane `k`.
    pub fn primary(&self, k: usize) -> Target {
        match k {
            0 => self.stick_x,
            1 => self.stick_y,
            2 => self.hand_l,
            3 => self.hand_r,
            4 => self.mod_wheel,
            _ => self.aftertouch,
        }
    }
    fn set_primary(&mut self, k: usize, t: Target) {
        match k {
            0 => self.stick_x = t,
            1 => self.stick_y = t,
            2 => self.hand_l = t,
            3 => self.hand_r = t,
            4 => self.mod_wheel = t,
            _ => self.aftertouch = t,
        }
    }
    /// The target of lane `k`, slot `j` (0 first, 1 second).
    pub fn target(&self, k: usize, j: usize) -> Target {
        if j == 0 { self.primary(k) } else { self.second[k] }
    }
    fn set_target(&mut self, k: usize, j: usize, t: Target) {
        if j == 0 { self.set_primary(k, t) } else { self.second[k] = t }
    }
    fn slots_of(&self, k: usize) -> Vec<(usize, Target)> {
        (0..2).map(|j| (j, self.target(k, j))).filter(|(_, t)| *t != Target::Off).collect()
    }
    /// The lanes as an ASSIGN table (for saving): target = position in `SHEET_TARGETS`.
    pub fn to_table(&self) -> Table {
        let mut t = Table::default();
        for (k, src) in LANES.iter().enumerate() {
            let i = src.index();
            t.explicit[i] = true;
            for (j, tg) in self.slots_of(k) {
                if let Some(pos) = SHEET_TARGETS.iter().position(|x| x.0 == tg) {
                    let mut sl = AsgSlot::new(pos, *src);
                    sl.label = tg.name().to_string();
                    sl.amount = self.amount[k][j];
                    sl.curve = self.curve[k];
                    t.slots[i].push(sl);
                }
            }
        }
        t
    }
    /// Takes the lanes from a saved table (a lane the table does not mention keeps its settings).
    pub fn from_table(&mut self, t: &Table) {
        for (k, src) in LANES.iter().enumerate() {
            let i = src.index();
            if !t.explicit[i] && t.slots[i].is_empty() {
                continue;
            }
            self.set_primary(k, Target::Off);
            self.second[k] = Target::Off;
            for (j, sl) in t.slots[i].iter().take(2).enumerate() {
                let pos = SHEET_TARGETS.iter().position(|x| x.0.name() == sl.label).unwrap_or(sl.target.min(5));
                self.set_target(k, j, SHEET_TARGETS[pos].0);
                self.amount[k][j] = sl.amount;
                self.curve[k] = sl.curve;
            }
        }
    }
}

/// The sheet's state for Plaits: its edits go straight into `ExprSettings`, which `perf` renders in the DSP.
#[derive(Default)]
pub struct PlaitsAssign {
    pub open: bool,
    learn: Option<(usize, usize)>,
    learn_base: Option<[f32; 5]>,
    /// The six surfaces as last seen (0..1; a stick axis is -1..1), for the live meters.
    pub seen: [f32; N_SOURCES],
    status: String,
    path: Option<std::path::PathBuf>,
    loaded: bool,
}

impl PlaitsAssign {
    /// Loads `saves/plaits/routes.json` into `expr` when `persist` is on.
    pub fn new(persist: bool, expr: &mut ExprSettings) -> Self {
        let path = persist.then(|| crate::app::play_kit::saves_root().join(crate::util::instance::save_key("plaits")).join("routes.json"));
        let mut a = PlaitsAssign { path, ..Default::default() };
        if let Some(f) = a.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| crate::app::assign::SavedFile::parse(&t)) {
            expr.from_table(&f.table());
            a.loaded = true;
        }
        a
    }

    pub fn set_path(&mut self, path: Option<std::path::PathBuf>) {
        self.path = path;
    }

    fn save(&self, expr: &ExprSettings) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        std::fs::write(path, serde_json::to_string_pretty(&crate::app::assign::SavedFile::of(&expr.to_table())).unwrap_or_default()).ok();
    }

    pub fn learning(&self) -> bool {
        self.learn.is_some()
    }

    pub fn take_status(&mut self) -> Option<String> {
        (!self.status.is_empty()).then(|| std::mem::take(&mut self.status))
    }

    /// One frame: the sheet's edit, the open flag, the meters, and learn (`knobs`: Harmonics, Timbre, Morph, Decay, Colour;
    /// `touched`: a sheet target the player picked, e.g. by tapping its Controls pad).
    pub fn tick(&mut self, expr: &mut ExprSettings, input: &Input, knobs: [f32; 5], touched: Option<usize>) {
        self.open = input.assign_open;
        self.seen = [0.0; N_SOURCES];
        let v = |s: Source| s.index();
        self.seen[v(Source::StickX)] = input.stick[0];
        self.seen[v(Source::StickY)] = input.stick[1];
        self.seen[v(Source::HandL)] = input.hands[0];
        self.seen[v(Source::HandR)] = input.hands[1];
        self.seen[v(Source::ModWheel)] = input.mod_wheel;
        self.seen[v(Source::Aftertouch)] = input.aftertouch;
        if let Some(cmd) = input.assign {
            self.command(expr, cmd, knobs);
        }
        if let Some((src, slot)) = self.learn {
            let base = *self.learn_base.get_or_insert(knobs);
            let hit = touched.or_else(|| (0..5).find(|&i| (knobs[i] - base[i]).abs() > 0.02));
            if let Some(t) = hit {
                self.learn = None;
                self.learn_base = None;
                self.command(expr, Cmd::Target { src: src as u8, slot: slot as u8, control: t as u16 }, knobs);
            }
        }
    }

    pub fn command(&mut self, expr: &mut ExprSettings, cmd: Cmd, knobs: [f32; 5]) {
        let lane = |src: u8| LANES.iter().position(|s| s.index() == src as usize);
        match cmd {
            Cmd::Target { src, slot, control } => {
                let (Some(k), Some((t, _))) = (lane(src), SHEET_TARGETS.get(control as usize)) else {
                    self.status = format!("{} is not routed in Plaits", SOURCES.get(src as usize).map_or("", |s| s.name()));
                    return;
                };
                let j = (slot as usize).min(1);
                if slot > 1 {
                    self.status = "Plaits pushes two parameters per surface".into();
                    return;
                }
                expr.set_target(k, j, *t);
                // A second target on a lane with no first one becomes the first.
                if j == 1 && expr.primary(k) == Target::Off {
                    expr.set_primary(k, *t);
                    expr.second[k] = Target::Off;
                }
                self.status = format!("{} now pushes {}", LANES[k].name(), t.name());
            }
            Cmd::Remove { src, slot } => {
                if let Some(k) = lane(src) {
                    if slot == 0 {
                        expr.set_primary(k, expr.second[k]);
                        expr.amount[k][0] = expr.amount[k][1];
                        expr.second[k] = Target::Off;
                        expr.amount[k][1] = DEFAULT_AMOUNT[k];
                    } else {
                        expr.second[k] = Target::Off;
                        expr.amount[k][1] = DEFAULT_AMOUNT[k];
                    }
                    self.status = format!("{} cleared", LANES[k].name());
                }
            }
            Cmd::ClearSource { src } => {
                if let Some(k) = lane(src) {
                    expr.set_primary(k, Target::Off);
                    expr.second[k] = Target::Off;
                    self.status = format!("{} cleared", LANES[k].name());
                }
            }
            Cmd::Amount { src, slot, pct } => {
                if let Some(k) = lane(src) {
                    expr.amount[k][(slot as usize).min(1)] = (pct as f32 / 100.0).clamp(-1.0, 1.0);
                }
            }
            Cmd::AmountStep { src, slot, delta } => {
                if let Some(k) = lane(src) {
                    let a = &mut expr.amount[k][(slot as usize).min(1)];
                    *a = (((*a * 100.0).round() + delta as f32) / 100.0).clamp(-1.0, 1.0);
                }
            }
            Cmd::CycleCurve { src, .. } => {
                if let Some(k) = lane(src) {
                    expr.curve[k] = expr.curve[k].next();
                }
            }
            Cmd::ToggleMode { .. } => self.status = "Plaits renders its surfaces in the DSP: they spring back".into(),
            Cmd::Learn { src, slot } => {
                if lane(src).is_some() {
                    self.learn = Some((src as usize, slot as usize));
                    self.learn_base = Some(knobs);
                    self.status = "Learn: turn a Plaits dial".into();
                    return;
                }
                self.status = "That surface is not routed in Plaits".into();
                return;
            }
            Cmd::CancelLearn => {
                self.learn = None;
                self.learn_base = None;
                self.status = "Learn cancelled".into();
                return;
            }
            Cmd::ResetDefaults => {
                let keep = (expr.theremin, expr.hand_range, expr.bend_range, expr.vel_colour, expr.audio_in, expr.sevenths);
                let d = ExprSettings::default();
                *expr = ExprSettings { theremin: keep.0, hand_range: keep.1, bend_range: keep.2, vel_colour: keep.3, audio_in: keep.4, sevenths: keep.5, ..d };
                self.status = "Back to Plaits' own routing".into();
                if let Some(p) = &self.path {
                    std::fs::remove_file(p).ok();
                }
                return;
            }
            Cmd::ClearAll => {
                for k in 0..6 {
                    expr.set_primary(k, Target::Off);
                    expr.second[k] = Target::Off;
                }
                self.status = "All assignments cleared".into();
            }
        }
        self.save(expr);
    }

    /// The sheet's model. `values`/`norms`: what each of `SHEET_TARGETS` reads now.
    pub fn view(&self, expr: &ExprSettings, values: &[String; 6], norms: &[f32; 6]) -> AssignView {
        // What the surfaces add to each parameter right now (Plaits renders it in the DSP, so the panel's own value does not move).
        let mut live = [0.0f32; 6];
        for (k, lane) in LANES.iter().enumerate() {
            let v = expr.curve[k].apply(self.seen[lane.index()]);
            for j in 0..2 {
                let t = expr.target(k, j);
                if t == Target::Off || t == Target::Pitch {
                    continue;
                }
                if let Some(pos) = SHEET_TARGETS.iter().position(|x| x.0 == t) {
                    live[pos] += expr.amount[k][j] * v;
                }
            }
        }
        let slot_view = |t: Target, pct: i32, curve: Curve| {
            let pos = SHEET_TARGETS.iter().position(|x| x.0 == t).unwrap_or(0);
            let norm = (norms[pos] + live[pos]).clamp(0.0, 1.0);
            let value = if live[pos].abs() > 0.004 { format!("{:.0}%", norm * 100.0) } else { values[pos].clone() };
            SlotView { label: t.name().to_string(), value, norm, pct, curve: curve.name(), mode: "Spring", stale: false }
        };
        let sources = SOURCES
            .iter()
            .map(|&s| {
                let i = s.index();
                let v = self.seen[i];
                match LANES.iter().position(|l| *l == s) {
                    Some(k) => {
                        let slots: Vec<SlotView> = expr.slots_of(k).into_iter().map(|(j, t)| slot_view(t, (expr.amount[k][j] * 100.0).round() as i32, expr.curve[k])).collect();
                        let note = if !slots.is_empty() {
                            String::new()
                        } else {
                            "not assigned".to_string()
                        };
                        let note = if s == Source::HandR && expr.theremin && expr.primary(k) == Target::Pitch { "plays the pitch (Theremin on)".to_string() } else { note };
                        SourceView { name: s.name(), position: if s.bipolar() { ((v + 1.0) / 2.0).clamp(0.0, 1.0) } else { v.clamp(0.0, 1.0) }, bipolar: s.bipolar(), note, can_add: slots.len() < 2, slots }
                    }
                    None => SourceView {
                        name: s.name(),
                        position: 0.0,
                        bipolar: false,
                        note: if s == Source::StickClick { "keeps the bent sound".into() } else { "not routed here: velocity sets Colour".into() },
                        slots: Vec::new(),
                        can_add: false,
                    },
                }
            })
            .collect();
        let targets = SHEET_TARGETS.iter().enumerate().map(|(i, (t, _))| TargetView { label: t.name().to_string(), value: values[i].clone(), norm: norms[i], pushable: true }).collect();
        let d = ExprSettings::default();
        let is_default = (0..6).all(|k| expr.primary(k) == d.primary(k) && expr.second[k] == Target::Off && expr.amount[k] == d.amount[k] && expr.curve[k] == Curve::Linear);
        AssignView { app: "Plaits".into(), sources, targets, learning: self.learn, is_default, status: self.status.clone(), spring_only: true }
    }
}

impl Default for ExprSettings {
    fn default() -> Self {
        Self {
            stick_x: Target::Timbre,
            stick_y: Target::Morph,
            hand_l: Target::Harmonics,
            hand_r: Target::Pitch,
            theremin: true,
            hand_range: 12,
            bend_range: 2,
            vel_colour: true,
            mod_wheel: Target::Morph,
            aftertouch: Target::Timbre,
            audio_in: Target::Off,
            sevenths: false,
            second: [Target::Off; 6],
            amount: std::array::from_fn(|k| [DEFAULT_AMOUNT[k]; 2]),
            curve: [Curve::Linear; 6],
        }
    }
}

/// The surfaces' current readings, gathered once per frame.
#[derive(Clone, Copy, Default, Debug)]
pub struct Surfaces {
    pub stick: [f32; 2],
    pub hands: [f32; 2],
    pub pitch_bend: f32,
    pub mod_wheel: f32,
    pub aftertouch: f32,
    /// Audio-input envelope, 0..1.
    pub audio_env: f32,
    /// Velocity (0..1) of the newest sounding note, for the accent.
    pub velocity: f32,
}

/// Offsets the audio thread adds on top of the knob values:
/// [Harmonics, Timbre, Morph, Decay, Colour (0..1 units), Pitch (semitones)].
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Perf {
    pub offsets: [f32; 6],
}

/// Below this a depth sensor reads "no hand" (sensor noise floor).
pub const HAND_FLOOR: f32 = 0.02;

/// Maps the surfaces to Plaits offsets. `hand_playing` = the right hand
/// is itself playing a theremin note, so it must not also bend pitch.
/// `stick_hold` is subtracted from the stick (see `PlayState::keep`).
pub fn perf(s: &ExprSettings, x: &Surfaces, stick_hold: [f32; 2], hand_playing: bool) -> Perf {
    let mut p = Perf::default();
    let sx = x.stick[0] - stick_hold[0];
    let sy = x.stick[1] - stick_hold[1];
    let hl = if x.hands[0] > HAND_FLOOR { x.hands[0] } else { 0.0 };
    let hr = if x.hands[1] > HAND_FLOOR { x.hands[1] } else { 0.0 };
    // Each surface: its reading, and the semitones one unit of it bends pitch at its default amount (the stick and the
    // wheel 2, aftertouch 1, a hand its whole range).
    let lanes = [(sx, 2.0), (sy, 2.0), (hl, s.hand_range as f32), (hr, s.hand_range as f32), (x.mod_wheel, 2.0), (x.aftertouch, 1.0)];
    for (k, (reading, unit)) in lanes.into_iter().enumerate() {
        let v = s.curve[k].apply(reading);
        for j in 0..2 {
            let t = s.target(k, j);
            // The right hand that is playing a theremin note must not also bend pitch.
            if k == 3 && hand_playing && t == Target::Pitch {
                continue;
            }
            if let Some(i) = t.slot() {
                let amount = s.amount[k][j];
                // Stick: bipolar, half the control's range each way; as pitch, +-2 semitones (at the default amount).
                p.offsets[i] += if i == 5 { v * unit * (amount / DEFAULT_AMOUNT[k]) } else { amount * v };
            }
        }
    }
    let mut add = |t: Target, amount: f32, pitch_semis: f32| {
        if let Some(i) = t.slot() {
            p.offsets[i] += if i == 5 { pitch_semis } else { amount };
        }
    };
    add(s.audio_in, x.audio_env * 0.6, x.audio_env * 2.0);
    if s.vel_colour {
        p.offsets[4] += (x.velocity - 0.6) * 0.5;
    }
    p.offsets[5] += x.pitch_bend * s.bend_range as f32;
    p
}

// ------------------------------------------------------------ voices

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum KeySrc {
    /// Pad index, chord tone.
    Pad(u8, u8),
    Midi(u8),
    Hand,
}

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub src: Option<KeySrc>,
    pub note: f32,
    pub vel: f32,
    pub gate: bool,
    pub age: u64,
}

impl Slot {
    const FREE: Slot = Slot { src: None, note: 48.0, vel: 1.0, gate: false, age: 0 };
}

/// 16-voice allocator shared by every note source. Releasing keeps the
/// slot's note (so the envelope's release tail stays on pitch) until it
/// is stolen.
pub struct Voices {
    pub slots: [Slot; 16],
    clock: u64,
}

impl Default for Voices {
    fn default() -> Self {
        Self { slots: [Slot::FREE; 16], clock: 0 }
    }
}

impl Voices {
    /// Bring the held set in line with `wanted` (src, note, velocity).
    pub fn sync(&mut self, wanted: &[(KeySrc, f32, f32)]) {
        for s in self.slots.iter_mut() {
            if s.gate && !wanted.iter().any(|w| Some(w.0) == s.src) {
                s.gate = false;
            }
        }
        for &(src, note, vel) in wanted {
            if let Some(s) = self.slots.iter_mut().find(|s| s.gate && s.src == Some(src)) {
                s.note = note; // continuous sources (the hand) glide
                continue;
            }
            self.clock += 1;
            let idx = self
                .slots
                .iter()
                .position(|s| !s.gate && s.src.is_none())
                .or_else(|| (0..16).filter(|&i| !self.slots[i].gate).min_by_key(|&i| self.slots[i].age))
                .unwrap_or_else(|| (0..16).min_by_key(|&i| self.slots[i].age).unwrap_or(0));
            self.slots[idx] = Slot { src: Some(src), note, vel, gate: true, age: self.clock };
        }
    }

    /// The most recently started sounding voice (mono priority: last note).
    pub fn newest(&self) -> Option<&Slot> {
        self.slots.iter().filter(|s| s.gate).max_by_key(|s| s.age)
    }

    /// The slot of `newest`.
    pub fn newest_index(&self) -> Option<usize> {
        (0..16).filter(|&i| self.slots[i].gate).max_by_key(|&i| self.slots[i].age)
    }

    #[allow(dead_code)] // read by the Slint play view and tests
    pub fn sounding(&self) -> usize {
        self.slots.iter().filter(|s| s.gate).count()
    }
}

// ------------------------------------------------------------- harmony

/// The notes of the chord on pitch rank `rank` (0 = lowest pad), in the
/// given scale and root, from `base` (MIDI note of rank 0).
///
/// For 7-note scales this is real diatonic harmony: stack every other
/// scale degree (1-3-5, plus 7 when asked), so each pad is that degree's
/// own triad/7th chord in the key. Other scales (pentatonic, blues,
/// chromatic...) don't stack into triads that way, so the pad's note gets
/// a major or minor triad -- whichever third the scale contains.
pub fn chord_notes(rank: i32, scale: usize, root: i32, base: i32, sevenths: bool) -> Vec<i32> {
    let iv = SCALE_TYPES[scale % SCALE_TYPES.len()].1;
    let len = iv.len() as i32;
    let at = |d: i32| base + root + iv[d.rem_euclid(len) as usize] + 12 * d.div_euclid(len);
    if len == 7 {
        let mut v = vec![at(rank), at(rank + 2), at(rank + 4)];
        if sevenths {
            v.push(at(rank + 6));
        }
        v
    } else {
        let n = at(rank);
        let pc = (n - base - root).rem_euclid(12);
        let has = |semi: i32| iv.contains(&((pc + semi) % 12));
        let third = if has(3) && !has(4) { 3 } else { 4 };
        let mut v = vec![n, n + third, n + 7];
        if sevenths {
            v.push(n + if third == 3 { 10 } else { 11 });
        }
        v
    }
}

/// The chord symbol suffix for `notes` (as `chord_notes` returns them):
/// "" major, "m", "dim", "aug", and the seventh forms. This is the one
/// place a pad's label gets its quality, so it cannot disagree with what
/// the pad plays.
pub fn chord_quality(notes: &[i32]) -> &'static str {
    if notes.len() < 3 {
        return "";
    }
    let (third, fifth) = (notes[1] - notes[0], notes[2] - notes[0]);
    if let Some(&sev) = notes.get(3) {
        return match (third, fifth, sev - notes[0]) {
            (4, 7, 11) => "maj7",
            (4, 7, 10) => "7",
            (3, 7, 10) => "m7",
            (3, 7, 11) => "mMaj7",
            (3, 6, 10) => "m7b5",
            (3, 6, 9) => "dim7",
            (4, 8, 11) => "augM7",
            (4, 8, 10) => "aug7",
            (4, 7, _) => "7",
            (3, 7, _) => "m7",
            _ => "7",
        };
    }
    match (third, fifth) {
        (4, 7) => "",
        (3, 7) => "m",
        (3, 6) => "dim",
        (4, 8) => "aug",
        (3, _) => "m",
        _ => "",
    }
}

// ------------------------------------------------------------- controls

/// The 16 controls of the Controls layer, in pad-rank order (bottom-left
/// first): the sound on the bottom rows, the playing setup on top.
pub const CONTROL_NAMES: [&str; 16] = [
    "Harmonics", "Timbre", "Morph", "Decay", "Attack", "Sustain", "Release", "Colour", "Engine", "Octave", "Root", "Scale",
    "Voices", "Arp", "Arp Rate", "Arp Pattern",
];

/// Knob pages on the play view: each page puts two controls on the knobs.
pub const HERO_PAGES: [[usize; 2]; 6] = [[0, 1], [2, 3], [4, 6], [7, 9], [12, 17], [16, 13]];

// --------------------------------------------------------------- moments

/// One whole sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub engine: u32,
    /// The firmware `engine` is an index of (`FIRMWARES` in plaits.rs). Optional so moments saved before the firmware choice
    /// still load, on whichever firmware is current.
    pub firmware: Option<u32>,
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
    pub decay: f32,
    pub attack: f32,
    pub sustain: f32,
    pub release: f32,
    pub colour: f32,
    pub octave: i32,
    // The playing setup. Optional so moments saved before these existed
    // still load (and leave the current key, voices and arp alone).
    pub root: Option<u32>,
    pub scale: Option<u32>,
    pub poly: Option<bool>,
    pub arp_on: Option<bool>,
    pub arp_rate: Option<f32>,
    pub arp_pattern: Option<u32>,
    pub sevenths: Option<bool>,
}

impl Moment {
    pub fn to_json(self) -> serde_json::Value {
        let mut v = serde_json::json!({
            "engine": self.engine, "harmonics": self.harmonics, "timbre": self.timbre, "morph": self.morph,
            "decay": self.decay, "attack": self.attack, "sustain": self.sustain, "release": self.release,
            "colour": self.colour, "octave": self.octave,
        });
        let o = v.as_object_mut().unwrap();
        if let Some(x) = self.firmware { o.insert("firmware".into(), x.into()); }
        if let Some(x) = self.root { o.insert("root".into(), x.into()); }
        if let Some(x) = self.scale { o.insert("scale".into(), x.into()); }
        if let Some(x) = self.poly { o.insert("poly".into(), x.into()); }
        if let Some(x) = self.arp_on { o.insert("arp_on".into(), x.into()); }
        if let Some(x) = self.arp_rate { o.insert("arp_rate".into(), x.into()); }
        if let Some(x) = self.arp_pattern { o.insert("arp_pattern".into(), x.into()); }
        if let Some(x) = self.sevenths { o.insert("sevenths".into(), x.into()); }
        v
    }
    pub fn from_json(v: &serde_json::Value) -> Option<Moment> {
        let f = |k: &str| v.get(k).and_then(|x| x.as_f64()).map(|x| (x as f32).clamp(0.0, 1.0));
        Some(Moment {
            engine: (v.get("engine")?.as_u64()? as u32).min(23),
            firmware: v.get("firmware").and_then(|x| x.as_u64()).map(|x| (x as u32).min(1)),
            harmonics: f("harmonics")?,
            timbre: f("timbre")?,
            morph: f("morph")?,
            decay: f("decay")?,
            attack: f("attack").unwrap_or(0.0),
            sustain: f("sustain").unwrap_or(1.0),
            release: f("release").unwrap_or(0.3),
            colour: f("colour").unwrap_or(0.5),
            octave: v.get("octave").and_then(|x| x.as_i64()).unwrap_or(0).clamp(-4, 4) as i32,
            root: v.get("root").and_then(|x| x.as_u64()).map(|x| (x as u32).min(11)),
            scale: v.get("scale").and_then(|x| x.as_u64()).map(|x| (x as u32).min(SCALE_TYPES.len() as u32 - 1)),
            poly: v.get("poly").and_then(|x| x.as_bool()),
            arp_on: v.get("arp_on").and_then(|x| x.as_bool()),
            arp_rate: v.get("arp_rate").and_then(|x| x.as_f64()).map(|x| (x as f32).clamp(0.5, 30.0)),
            arp_pattern: v.get("arp_pattern").and_then(|x| x.as_u64()).map(|x| x as u32),
            sevenths: v.get("sevenths").and_then(|x| x.as_bool()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diatonic_chords_follow_the_key() {
        // C major (scale 1): rank 0 = C E G, rank 1 = D F A (minor), rank 4 = G B D.
        assert_eq!(chord_notes(0, 1, 0, 48, false), vec![48, 52, 55]);
        assert_eq!(chord_notes(1, 1, 0, 48, false), vec![50, 53, 57]);
        assert_eq!(chord_notes(4, 1, 0, 48, true), vec![55, 59, 62, 65]);
        // A minor pentatonic (scale 7, root 9): C is in it with Eb not, so C gets major
        let n = chord_notes(1, 7, 9, 48, false);
        assert_eq!(n[0], 48 + 9 + 3);
        assert_eq!(n[1] - n[0], 4);
    }

    #[test]
    fn voices_allocate_release_and_glide() {
        let mut v = Voices::default();
        v.sync(&[(KeySrc::Pad(0, 0), 60.0, 1.0), (KeySrc::Midi(64), 64.0, 0.5)]);
        assert_eq!(v.sounding(), 2);
        assert_eq!(v.newest().unwrap().note, 64.0);
        v.sync(&[(KeySrc::Midi(64), 64.0, 0.5), (KeySrc::Hand, 70.0, 1.0)]);
        assert_eq!(v.sounding(), 2, "pad released, hand added");
        v.sync(&[(KeySrc::Midi(64), 64.0, 0.5), (KeySrc::Hand, 72.5, 1.0)]);
        assert_eq!(v.slots.iter().find(|s| s.src == Some(KeySrc::Hand)).unwrap().note, 72.5, "hand glides in place");
        let many: Vec<_> = (0..20).map(|i| (KeySrc::Midi(i), i as f32, 1.0)).collect();
        v.sync(&many);
        assert_eq!(v.sounding(), 16, "never more than 16 voices");
    }

    /// The routing as it was before the ASSIGN sheet: the default `perf` must equal it, bit for bit.
    fn legacy_perf(s: &ExprSettings, x: &Surfaces, stick_hold: [f32; 2], hand_playing: bool) -> Perf {
        let mut p = Perf::default();
        let mut add = |t: Target, amount: f32, pitch_semis: f32| {
            if let Some(i) = t.slot() {
                p.offsets[i] += if i == 5 { pitch_semis } else { amount };
            }
        };
        let sx = x.stick[0] - stick_hold[0];
        let sy = x.stick[1] - stick_hold[1];
        add(s.stick_x, sx * 0.5, sx * 2.0);
        add(s.stick_y, sy * 0.5, sy * 2.0);
        let hl = if x.hands[0] > HAND_FLOOR { x.hands[0] } else { 0.0 };
        let hr = if x.hands[1] > HAND_FLOOR { x.hands[1] } else { 0.0 };
        add(s.hand_l, hl * 0.6, hl * s.hand_range as f32);
        if !(hand_playing && s.hand_r == Target::Pitch) {
            add(s.hand_r, hr * 0.6, hr * s.hand_range as f32);
        }
        add(s.mod_wheel, x.mod_wheel * 0.5, x.mod_wheel * 2.0);
        add(s.aftertouch, x.aftertouch * 0.5, x.aftertouch * 1.0);
        add(s.audio_in, x.audio_env * 0.6, x.audio_env * 2.0);
        if s.vel_colour {
            p.offsets[4] += (x.velocity - 0.6) * 0.5;
        }
        p.offsets[5] += x.pitch_bend * s.bend_range as f32;
        p
    }

    #[test]
    fn the_default_routing_sounds_exactly_as_it_did_before_the_sheet_existed() {
        let mut variants = vec![ExprSettings::default()];
        let mut rerouted = ExprSettings::default();
        rerouted.stick_x = Target::Pitch;
        rerouted.hand_l = Target::Pitch;
        rerouted.mod_wheel = Target::Morph;
        rerouted.audio_in = Target::Decay;
        rerouted.hand_range = 7;
        variants.push(rerouted);
        let mut n = 0;
        for s in &variants {
            for step in 0..=20 {
                let u = step as f32 / 20.0;
                for (a, b) in [(u, 1.0 - u), (-u, u), (u, -u)] {
                    let x = Surfaces { stick: [a, b], hands: [u, 1.0 - u], pitch_bend: a * 0.3, mod_wheel: u, aftertouch: 1.0 - u, audio_env: u * 0.5, velocity: b.abs() };
                    for hold in [[0.0; 2], [0.2, -0.1]] {
                        for playing in [false, true] {
                            assert_eq!(perf(s, &x, hold, playing), legacy_perf(s, &x, hold, playing), "{x:?} {hold:?} {playing}");
                            n += 1;
                        }
                    }
                }
            }
        }
        assert!(n > 500);
    }

    #[test]
    fn the_sheet_sets_amount_curve_and_a_second_target_on_the_same_surface() {
        let mut s = ExprSettings::default();
        let mut a = PlaitsAssign::default();
        let k = [0.5; 5];
        let x = Surfaces { stick: [1.0, 0.0], ..Default::default() };
        // stick X (timbre) -> also Decay, inverted, at 30 %
        a.command(&mut s, Cmd::Target { src: Source::StickX.index() as u8, slot: 1, control: 3 }, k);
        a.command(&mut s, Cmd::Amount { src: Source::StickX.index() as u8, slot: 1, pct: -30 }, k);
        let p = perf(&s, &x, [0.0; 2], false);
        assert_eq!(p.offsets[1], 0.5, "the first target keeps its default 50%");
        assert!((p.offsets[3] + 0.3).abs() < 1e-6, "{:?}", p.offsets);
        a.command(&mut s, Cmd::Amount { src: Source::StickX.index() as u8, slot: 0, pct: 100 }, k);
        a.command(&mut s, Cmd::CycleCurve { src: Source::StickX.index() as u8, slot: 0 }, k);
        let p = perf(&s, &Surfaces { stick: [0.5, 0.0], ..Default::default() }, [0.0; 2], false);
        assert!((p.offsets[1] - 0.25).abs() < 1e-6, "expo at half travel and 100%: {:?}", p.offsets);
        // Pitch scales with the amount, and a negative amount inverts it.
        a.command(&mut s, Cmd::Target { src: Source::StickY.index() as u8, slot: 0, control: 5 }, k);
        let up = perf(&s, &Surfaces { stick: [0.0, 1.0], ..Default::default() }, [0.0; 2], false).offsets[5];
        a.command(&mut s, Cmd::Amount { src: Source::StickY.index() as u8, slot: 0, pct: -100 }, k);
        let down = perf(&s, &Surfaces { stick: [0.0, 1.0], ..Default::default() }, [0.0; 2], false).offsets[5];
        assert!((up - 2.0).abs() < 1e-6 && (down + 4.0).abs() < 1e-6, "{up} {down}");
        // Not a Plaits surface: refused with a reason.
        a.command(&mut s, Cmd::Target { src: Source::Pressure.index() as u8, slot: 0, control: 0 }, k);
        assert!(a.take_status().unwrap().contains("not routed"));
        a.command(&mut s, Cmd::ResetDefaults, k);
        assert_eq!(perf(&s, &x, [0.0; 2], false), legacy_perf(&ExprSettings::default(), &x, [0.0; 2], false));
    }

    #[test]
    fn plaits_surfaces_round_trip_through_the_saved_table_and_learn_takes_a_turned_dial() {
        let mut s = ExprSettings::default();
        s.second[0] = Target::Decay;
        s.amount[0] = [0.25, -0.4];
        s.curve[0] = Curve::Soft;
        s.hand_r = Target::Off;
        let t = s.to_table();
        let mut back = ExprSettings::default();
        back.from_table(&t);
        assert_eq!(back.second[0], Target::Decay);
        assert_eq!(back.amount[0], [0.25, -0.4]);
        assert_eq!(back.curve[0], Curve::Soft);
        assert_eq!(back.hand_r, Target::Off);
        assert_eq!(back.stick_y, Target::Morph);
        // learn
        let mut a = PlaitsAssign::default();
        let mut e = ExprSettings::default();
        a.command(&mut e, Cmd::Learn { src: Source::HandL.index() as u8, slot: 0 }, [0.5; 5]);
        a.tick(&mut e, &Input::default(), [0.5; 5], None);
        assert_eq!(e.hand_l, Target::Harmonics);
        a.tick(&mut e, &Input::default(), [0.5, 0.5, 0.5, 0.9, 0.5], None);
        assert_eq!(e.hand_l, Target::Decay, "turning Decay while learning assigns it");
    }

    #[test]
    fn expression_routes_and_respects_settings() {
        let s = ExprSettings::default();
        let mut x = Surfaces { velocity: 0.6, ..Default::default() };
        assert_eq!(perf(&s, &x, [0.0; 2], false), Perf::default(), "nothing touched = no change");
        x.stick = [1.0, -0.5];
        x.hands = [0.5, 0.25];
        x.pitch_bend = -1.0;
        let p = perf(&s, &x, [0.0; 2], false);
        assert!((p.offsets[1] - 0.5).abs() < 1e-6, "stick x -> timbre");
        assert!((p.offsets[2] + 0.25).abs() < 1e-6, "stick y -> morph");
        assert!((p.offsets[0] - 0.3).abs() < 1e-6, "left hand -> harmonics");
        assert!((p.offsets[5] - (0.25 * 12.0 - 2.0)).abs() < 1e-5, "right hand bends, minus pitch bend");
        let p2 = perf(&s, &x, [0.0; 2], true);
        assert!((p2.offsets[5] + 2.0).abs() < 1e-5, "a theremin hand doesn't also bend");
        let held = perf(&s, &x, [1.0, -0.5], false);
        assert!(held.offsets[1].abs() < 1e-6, "kept stick position cancels");
    }

    #[test]
    fn moments_round_trip_through_json() {
        let m = Moment { engine: 13, firmware: Some(1), harmonics: 0.1, timbre: 0.2, morph: 0.3, decay: 0.4, attack: 0.0, sustain: 1.0, release: 0.3, colour: 0.7, octave: -1, root: Some(7), scale: Some(2), poly: Some(true), arp_on: Some(false), arp_rate: Some(12.5), arp_pattern: Some(1), sevenths: Some(true) };
        assert_eq!(Moment::from_json(&m.to_json()), Some(m));
        let old = serde_json::json!({"engine": 3, "harmonics": 0.1, "timbre": 0.2, "morph": 0.3, "decay": 0.4});
        assert_eq!(Moment::from_json(&old).unwrap().root, None, "a moment saved before the key was stored leaves the key alone");
        assert_eq!(Moment::from_json(&old).unwrap().firmware, None, "a moment saved before the firmware choice keeps the current firmware");
        assert_eq!(Moment::from_json(&serde_json::json!({"engine": 3})), None, "a broken entry is skipped, not guessed");
    }
}
