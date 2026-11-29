//! Studio v2: the wide canvas. Five panels, 704 px each with a 16 px gap (`SPEC`): SOURCE, LOOPS, FX, MOD and
//! ARRANGE, LOOPS first. What each panel is and does is in `docs/STUDIO.md`; the mechanism that pans them is
//! `ui_kit::pan` (`docs/WIDE_CANVAS.md`).
//!
//! The picture and its touch map are one list: `StudioApp::widgets` turns what the Studio knows and where the player
//! is into widgets in canvas coordinates (the header and the project sheet are `fixed` to the window); `paint` draws
//! the 800 x 432 window of that list at `view_x`, and a touch is tested against the same list, so a button is where it
//! is drawn. The edge strips and the slider belong to the shell. Flat tiles on black, one accent, Barlow 14 px and up.
//!
//! Controls: a finger on a tile or slider. The D-pad turns the focused dial (the slider touched last); at the end of its
//! range, or with none focused, left and right hop a panel. UP / DOWN pick the track. SELECT launches the cursor's clip.
//! A long press on the project's name opens the project sheet (NEW, OPEN, SAVE, EXPORT, CLASSIC VIEW).

#[allow(unused_imports)]
use crate::ui_kit::wide_kit::{accent, fill};

use super::insert::{Insert, Key, Kind, NPAR, SLOTS};
use super::modsrc::*;
use super::*;
use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::ui_kit::pan::{PanSettings, Panel, WideSpec};
use crate::ui_kit::{self, text as draw_text, Face};

pub const W: i32 = 800;
pub const H: i32 = 432;
pub const PANEL_W: i32 = 704;
pub const GAP: i32 = 16;
pub const MARGIN: i32 = 48;
pub const P_SOURCE: usize = 0;
pub const P_LOOPS: usize = 1;
pub const P_FX: usize = 2;
pub const P_MOD: usize = 3;
pub const P_ARR: usize = 4;
pub const PANELS: [Panel; 5] = [
    Panel { name: "SOURCE", width: PANEL_W },
    Panel { name: "LOOPS", width: PANEL_W },
    Panel { name: "FX", width: PANEL_W },
    Panel { name: "MOD", width: PANEL_W },
    Panel { name: "ARRANGE", width: PANEL_W },
];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: GAP, margin: MARGIN };

/// The canvas x where panel `p` starts.
pub fn px(p: usize) -> i32 {
    p as i32 * (PANEL_W + GAP)
}

const REC: u32 = 0xD03030;
const PAL: [u32; 8] = [0xE8705F, 0x4FB6D9, 0xA58BE8, 0xE9B44C, 0x6FCF8E, 0xE06FA9, 0x9AA7B8, 0xD9A15B];
/// Scenes the LOOPS grid shows at a time, tracks in the SOURCE list and the SOURCE page size.
pub const SCENE_ROWS: usize = 5;
pub const SRC_PAGE: usize = 9;
pub const ROUTE_ROWS: usize = 3;
/// How long a press on the project's name must last to open the project sheet.
pub const LONG_PRESS_MS: u128 = 600;
/// Bars the ARRANGE panel shows at its zoom steps.
pub const ZOOMS: [f64; 4] = [8.0, 16.0, 32.0, 64.0];

// ------------------------------------------------------------------ the categories (SOURCE)

static TAGS: Mutex<Vec<(String, &'static str)>> = Mutex::new(Vec::new());

/// An app's `studio_tag` (the registry tells it when it declares the app). Copies of an app carry the same tag.
pub fn set_tag(id: &str, tag: &str) {
    let Some(t) = crate::manifest::STUDIO_TAGS.iter().find(|t| **t == tag) else { return };
    let mut v = TAGS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = v.iter_mut().find(|(i, _)| i == id) {
        e.1 = t;
    } else {
        v.push((id.to_string(), t));
    }
}

pub fn tag_of(id: &str) -> Option<&'static str> {
    TAGS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| i == id).map(|(_, t)| *t)
}

fn tagged(tag: &str) -> Vec<String> {
    TAGS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(_, t)| *t == tag).map(|(i, _)| i.clone()).collect()
}

/// The category chips, in order: the six tags, then everything.
pub const CATS: [&str; 7] = ["DRUMS", "BASS", "SYNTH", "SAMPLER", "VOCAL", "AUDIO IN", "ANY"];

/// One row of the SOURCE list.
#[derive(Clone, PartialEq, Debug)]
pub enum Src {
    /// No instrument: the track plays nothing.
    Nothing,
    /// A note instrument: its slot on the NoteBus, its name and the app that owns it.
    Inst { idx: usize, name: String, owner: String },
    /// An audio-in app: the track records this AudioBus source.
    Audio { name: String },
}

impl Src {
    pub fn label(&self) -> String {
        match self {
            Src::Nothing => "NOTHING".into(),
            Src::Inst { name, .. } => name.to_uppercase(),
            Src::Audio { name } => name.to_uppercase(),
        }
    }
}

// ------------------------------------------------------------------ the widget list

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x as f32 && y >= self.y as f32 && x < (self.x + self.w) as f32 && y < (self.y + self.h) as f32
    }
    pub fn center(&self) -> (f32, f32) {
        ((self.x + self.w / 2) as f32, (self.y + self.h / 2) as f32)
    }
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Plain,
    Accent,
    Quiet,
}

/// The project sheet's buttons.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Proj {
    New,
    OpenList,
    Open(u8),
    Save,
    SaveNew,
    ExpMix,
    ExpStems,
    ExpMidi,
    Classic,
    OpenPage(i8),
    Back,
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    // the header
    Title,
    Play,
    StopAll,
    Bpm(i8),
    // SOURCE
    Track(u8),
    Cat(u8),
    SrcPage(i8),
    Src(u8),
    // LOOPS
    Clip(u8, u8),
    Scene(u8),
    ScenePage,
    TrackHead(u8),
    // FX
    FxSlot(u8),
    FxAdd(u8),
    FxOn,
    FxMove(i8),
    FxDel,
    FxPar(u8),
    FxKey(i8),
    Strip(u8),
    // MOD
    ModSel(u8),
    ModLearn(u8),
    ModSet(u8, i8),
    RoutePage,
    RouteDepth(u8),
    RouteLearn(u8),
    RouteDel(u8),
    // ARRANGE
    ArrRec,
    ArrPlay,
    ArrLoop,
    ArrZoom(i8),
    ArrScroll(i8),
    ArrLane(u8),
    // the project sheet
    P(Proj),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Look {
    /// A tile with a label; `right` is a second, smaller line; `bar` a thin meter along the bottom.
    Btn { label: String, right: String, on: bool, rgb: u32, bar: Option<f32> },
    Slider { label: String, value: String, frac: f32, rgb: u32 },
    Text { s: String, tone: Tone, big: bool },
    Cell { state: u8, rgb: u32 },
    Meter { frac: f32, label: String },
    Lane { t: u8 },
    Ruler,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Wd {
    pub r: Rect,
    pub fixed: bool,
    pub act: Option<Act>,
    pub look: Look,
}

fn btn(r: Rect, label: impl Into<String>, right: impl Into<String>, on: bool, rgb: u32, act: Act) -> Wd {
    Wd { r, fixed: false, act: Some(act), look: Look::Btn { label: label.into(), right: right.into(), on, rgb, bar: None } }
}

fn text(r: Rect, s: impl Into<String>, tone: Tone, big: bool) -> Wd {
    Wd { r, fixed: false, act: None, look: Look::Text { s: s.into(), tone, big } }
}

fn slider(r: Rect, label: impl Into<String>, value: impl Into<String>, frac: f32, rgb: u32, act: Act) -> Wd {
    Wd { r, fixed: false, act: Some(act), look: Look::Slider { label: label.into(), value: value.into(), frac, rgb } }
}

fn fixed(mut w: Wd) -> Wd {
    w.fixed = true;
    w
}

// ------------------------------------------------------------------ the state

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sheet {
    None,
    Root,
    Open,
}

/// What the D-pad's left and right turn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dial {
    /// Parameter `k` of the selected insert.
    Fx(u8),
    /// The depth of route `i`.
    Route(u8),
    /// 0 volume, 1 pan, 2 send A, 3 send B of the selected track.
    Strip(u8),
}

pub struct WideUi {
    /// The wide canvas is the Studio's face; off, the classic five views show instead (project sheet: CLASSIC VIEW).
    pub on: bool,
    pub cat: usize,
    pub src_page: usize,
    pub scene_page: usize,
    pub fx_sel: usize,
    pub mod_sel: usize,
    pub route_page: usize,
    pub zoom: usize,
    /// First bar the ARRANGE panel shows.
    pub scroll: f64,
    pub arr_lane: usize,
    pub sheet: Sheet,
    pub open_page: usize,
    pub projects: Vec<String>,
    pub dial: Option<Dial>,
    /// The panel the app wants in view (the shell takes it once) and a D-pad hop it did not use.
    pub at: usize,
    pub focus: Option<usize>,
    pub hop: i32,
    pub pan: PanSettings,
    drag: Option<(Rect, Act)>,
    down: bool,
    view: f32,
    title_down: Option<std::time::Instant>,
}

impl WideUi {
    pub fn new() -> WideUi {
        WideUi {
            on: true,
            cat: 2,
            src_page: 0,
            scene_page: 0,
            fx_sel: 0,
            mod_sel: 0,
            route_page: 0,
            zoom: 1,
            scroll: 0.0,
            arr_lane: 0,
            sheet: Sheet::None,
            open_page: 0,
            projects: Vec::new(),
            dial: None,
            at: P_LOOPS,
            focus: Some(P_LOOPS),
            hop: 0,
            pan: PanSettings::default(),
            drag: None,
            down: false,
            view: 0.0,
            title_down: None,
        }
    }
}

impl Default for WideUi {
    fn default() -> Self {
        WideUi::new()
    }
}

// ------------------------------------------------------------------ words

fn short(s: &str, n: usize) -> String {
    let s: String = s.chars().map(|c| if c.is_ascii() { c.to_ascii_uppercase() } else { '?' }).collect();
    if s.chars().count() <= n {
        s
    } else {
        s.chars().take(n).collect()
    }
}

pub fn key_label(k: &Key) -> String {
    match k {
        Key::Own => "OWN SIGNAL".into(),
        Key::Track(n) => format!("TRACK {}", n + 1),
        Key::App(a) => short(a, 18),
    }
}

pub fn src_name(s: &ModSrc) -> String {
    match s {
        ModSrc::Lfo1 => "LFO 1".into(),
        ModSrc::Lfo2 => "LFO 2".into(),
        ModSrc::Random => "RANDOM".into(),
        ModSrc::Env => "ENV".into(),
        ModSrc::Follow => "FOLLOW".into(),
        ModSrc::App(a) => short(a, 14),
    }
}

pub fn src_of(i: usize) -> ModSrc {
    [ModSrc::Lfo1, ModSrc::Lfo2, ModSrc::Random, ModSrc::Env, ModSrc::Follow][i.min(4)].clone()
}

const SHAPES: [&str; 4] = ["SINE", "TRI", "SAW", "SQUARE"];
const RATES: [(f32, f32); 12] = [(16.0, 0.0), (8.0, 0.0), (4.0, 0.0), (2.0, 0.0), (1.0, 0.0), (0.5, 0.0), (0.0, 0.1), (0.0, 0.25), (0.0, 0.5), (0.0, 1.0), (0.0, 2.0), (0.0, 5.0)];

fn rate_text(beats: f32, hz: f32) -> String {
    if beats > 0.0 {
        format!("{} BEAT{}", beats, if beats == 1.0 { "" } else { "S" })
    } else {
        format!("{:.2} HZ", hz)
    }
}

fn rate_step(beats: f32, hz: f32, dir: i8) -> (f32, f32) {
    let cur = RATES.iter().position(|r| (r.0 - beats).abs() < 0.01 && (r.1 - hz).abs() < 0.01).unwrap_or(if beats > 0.0 { 4 } else { 9 });
    RATES[(cur as i32 + dir as i32).clamp(0, RATES.len() as i32 - 1) as usize]
}

fn near_step(opts: &[f32], cur: f32, dir: i8) -> f32 {
    let i = opts.iter().enumerate().min_by(|a, b| (a.1 - cur).abs().partial_cmp(&(b.1 - cur).abs()).unwrap_or(std::cmp::Ordering::Equal)).map_or(0, |x| x.0);
    opts[(i as i32 + dir as i32).clamp(0, opts.len() as i32 - 1) as usize]
}

const ATTACKS: [f32; 6] = [1.0, 5.0, 20.0, 50.0, 100.0, 250.0];
const DECAYS: [f32; 6] = [50.0, 150.0, 300.0, 600.0, 1200.0, 2500.0];
const SMOOTHS: [f32; 6] = [20.0, 50.0, 80.0, 150.0, 300.0, 600.0];
const GLIDES: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// The settings of modulator `m` as (name, value) pairs; `ModSet(k, dir)` steps the k-th.
pub fn mod_settings(c: &ModCfg, m: usize) -> Vec<(&'static str, String)> {
    match m {
        0 | 1 => {
            let l = c.lfo[m];
            vec![("SHAPE", SHAPES[l.shape.min(3) as usize].into()), ("RATE", rate_text(l.beats, l.hz))]
        }
        2 => vec![("RATE", rate_text(c.rnd.beats, c.rnd.hz)), ("GLIDE", format!("{:.0} %", c.rnd.slew * 100.0))],
        3 => vec![("FROM", format!("TRACK {}", c.env.src + 1)), ("ATTACK", format!("{:.0} MS", c.env.attack_ms)), ("DECAY", format!("{:.0} MS", c.env.decay_ms))],
        _ => vec![("FROM", format!("TRACK {}", c.fol.src + 1)), ("SMOOTH", format!("{:.0} MS", c.fol.smooth_ms))],
    }
}

fn mod_summary(c: &ModCfg, m: usize) -> String {
    let s = mod_settings(c, m);
    match m {
        0 | 1 | 2 => format!("{} {}", s[0].1, s[1].1),
        _ => s[0].1.clone(),
    }
}

fn step_mod(c: &mut ModCfg, m: usize, k: usize, dir: i8) {
    match (m, k) {
        (0 | 1, 0) => c.lfo[m].shape = (c.lfo[m].shape as i32 + dir as i32).rem_euclid(4) as u8,
        (0 | 1, _) => {
            let (b, h) = rate_step(c.lfo[m].beats, c.lfo[m].hz, dir);
            c.lfo[m].beats = b;
            c.lfo[m].hz = if h > 0.0 { h } else { c.lfo[m].hz };
        }
        (2, 0) => {
            let (b, h) = rate_step(c.rnd.beats, c.rnd.hz, dir);
            c.rnd.beats = b;
            c.rnd.hz = if h > 0.0 { h } else { c.rnd.hz };
        }
        (2, _) => c.rnd.slew = near_step(&GLIDES, c.rnd.slew, dir),
        (3, 0) => c.env.src = (c.env.src as i32 + dir as i32).rem_euclid(TRACKS as i32) as u8,
        (3, 1) => c.env.attack_ms = near_step(&ATTACKS, c.env.attack_ms, dir),
        (3, _) => c.env.decay_ms = near_step(&DECAYS, c.env.decay_ms, dir),
        (_, 0) => c.fol.src = (c.fol.src as i32 + dir as i32).rem_euclid(TRACKS as i32) as u8,
        (_, _) => c.fol.smooth_ms = near_step(&SMOOTHS, c.fol.smooth_ms, dir),
    }
}

fn tri(c: &mut Canvas, cx: i32, cy: i32, s: i32, rgb: u32) {
    let (l, r) = ((cx - s / 3) as f32, (cx - s / 3 + s) as f32);
    c.fill_poly(&[(l, cy as f32 - s as f32 / 2.0), (r, cy as f32), (l, cy as f32 + s as f32 / 2.0)], rgb, 1.0);
}

fn lines(s: &str, per: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for w in s.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + w.chars().count() > per {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(w);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

// ------------------------------------------------------------------ building the picture

impl StudioApp {
    fn sel_track(&self) -> usize {
        self.st.sel.0.min(TRACKS - 1)
    }

    fn dst_label(&self, d: &ModDst) -> String {
        match d {
            ModDst::Vol(t) => format!("T{} VOLUME", t + 1),
            ModDst::Pan(t) => format!("T{} PAN", t + 1),
            ModDst::SendA(t) => format!("T{} SEND A", t + 1),
            ModDst::SendB(t) => format!("T{} SEND B", t + 1),
            ModDst::Fx { t, slot, param } => {
                let k = self.st.p.tracks.get(*t as usize).and_then(|tr| tr.fx.get(*slot as usize)).map_or(Kind::Off, |i| i.kind);
                format!("T{} {} {}", t + 1, short(k.label(), 7), k.names().get(*param as usize).copied().unwrap_or(""))
            }
            ModDst::Input(n) => short(n, 22),
        }
    }

    /// The SOURCE list for category `cat`: nothing, then every instrument (or audio source) the category holds.
    pub fn sources(&self, cat: usize) -> Vec<Src> {
        let mut v = vec![Src::Nothing];
        if cat == 5 {
            for id in tagged("audio-in") {
                for ix in self.st.bus.owned_indices(&id) {
                    v.push(Src::Audio { name: self.st.bus.source_name(ix) });
                }
            }
            return v;
        }
        let mut inst: Vec<Src> = self
            .st
            .notes
            .instruments()
            .into_iter()
            .filter(|(_, _, owner)| match tag_of(owner) {
                Some(t) => cat == 6 || CATS[cat].eq_ignore_ascii_case(t) || (cat < 5 && crate::manifest::STUDIO_TAGS[cat] == t),
                None => cat == 6,
            })
            .map(|(idx, name, owner)| Src::Inst { idx, name, owner })
            .collect();
        inst.sort_by_key(|s| s.label());
        v.extend(inst);
        v
    }

    fn key_options(&self, t: usize) -> Vec<Key> {
        let mut v = vec![Key::Own];
        v.extend((0..TRACKS as u8).filter(|j| *j as usize != t).map(Key::Track));
        v.extend(self.st.key_sources().into_iter().map(Key::App));
        v
    }

    fn head(&self, v: &mut Vec<Wd>) {
        let p = &self.st.p;
        let title = format!("{}{}", short(&p.name, 14), if self.st.dirty { " *" } else { "" });
        v.push(fixed(btn(Rect::new(8, 4, 200, 44), title, "", false, accent(), Act::Title)));
        let run = self.st.clock.running();
        v.push(fixed(btn(Rect::new(216, 4, 72, 44), if run { "STOP" } else { "PLAY" }, "", run, accent(), Act::Play)));
        v.push(fixed(btn(Rect::new(292, 4, 96, 44), "STOP ALL", "", false, accent(), Act::StopAll)));
        v.push(fixed(btn(Rect::new(396, 4, 48, 44), "-", "", false, accent(), Act::Bpm(-1))));
        v.push(fixed(text(Rect::new(444, 4, 80, 44), format!("{:.0}", p.bpm), Tone::Plain, true)));
        v.push(fixed(btn(Rect::new(524, 4, 48, 44), "+", "", false, accent(), Act::Bpm(1))));
        v.push(fixed(text(Rect::new(580, 4, 212, 44), short(&self.st.status, 30), Tone::Quiet, false)));
    }

    fn chips(&self, v: &mut Vec<Wd>, ox: i32) {
        let sel = self.sel_track();
        for t in 0..TRACKS {
            let tr = &self.st.p.tracks[t];
            let what = if tr.kind == TrackKind::Audio {
                tr.input.clone().unwrap_or_else(|| "AUDIO".into())
            } else {
                let l = self.st.instrument_label(t);
                if l == "no instrument" { "-".into() } else { l }
            };
            v.push(btn(Rect::new(ox + t as i32 * 86, 56, 82, 44), format!("T{}", t + 1), short(&what, 8), t == sel, PAL[tr.color as usize % 8], Act::Track(t as u8)));
        }
    }

    fn p_source(&self, v: &mut Vec<Wd>) {
        let ox = px(P_SOURCE);
        self.chips(v, ox);
        for (i, name) in CATS.iter().enumerate() {
            v.push(btn(Rect::new(ox + i as i32 * 100, 104, 94, 44), *name, "", i == self.wide.cat, accent(), Act::Cat(i as u8)));
        }
        let list = self.sources(self.wide.cat);
        let pages = list.len().div_ceil(SRC_PAGE).max(1);
        let page = self.wide.src_page.min(pages - 1);
        let t = self.sel_track();
        let tr = &self.st.p.tracks[t];
        for k in 0..SRC_PAGE {
            let Some(s) = list.get(page * SRC_PAGE + k) else { break };
            let (c, r) = (k % 3, k / 3);
            let current = match s {
                Src::Nothing => tr.kind == TrackKind::Midi && self.st.instrument_label(t) == "no instrument",
                Src::Inst { name, .. } => tr.kind == TrackKind::Midi && self.st.instrument_label(t) == *name,
                Src::Audio { name } => tr.kind == TrackKind::Audio && tr.input.as_deref() == Some(name.as_str()),
            };
            v.push(btn(Rect::new(ox + c as i32 * 240, 152 + r as i32 * 52, 224, 48), short(&s.label(), 22), "", current, PAL[tr.color as usize % 8], Act::Src(k as u8)));
        }
        v.push(btn(Rect::new(ox, 312, 96, 48), "<", "", false, accent(), Act::SrcPage(-1)));
        v.push(text(Rect::new(ox + 100, 312, 96, 48), format!("PAGE {}/{}", page + 1, pages), Tone::Plain, false));
        v.push(btn(Rect::new(ox + 200, 312, 96, 48), ">", "", false, accent(), Act::SrcPage(1)));
        v.push(text(Rect::new(ox + 312, 312, 392, 48), format!("T{} PLAYS {}", t + 1, short(&if tr.kind == TrackKind::Audio { tr.input.clone().unwrap_or_else(|| "NOTHING".into()) } else { self.st.instrument_label(t) }, 24)), Tone::Quiet, false));
    }

    fn p_loops(&self, v: &mut Vec<Wd>) {
        let ox = px(P_LOOPS);
        let sel = self.sel_track();
        let first = self.wide.scene_page * SCENE_ROWS;
        v.push(btn(Rect::new(ox, 56, 80, 40), format!("{}-{}", first + 1, (first + SCENE_ROWS).min(SCENES)), "", false, accent(), Act::ScenePage));
        for t in 0..TRACKS {
            let tr = &self.st.p.tracks[t];
            v.push(btn(Rect::new(ox + 88 + t as i32 * 76, 56, 72, 40), short(&tr.name, 6), "", t == sel, PAL[tr.color as usize % 8], Act::TrackHead(t as u8)));
        }
        for r in 0..SCENE_ROWS {
            let s = first + r;
            if s >= SCENES {
                break;
            }
            let y = 100 + r as i32 * 52;
            v.push(btn(Rect::new(ox, y, 80, 48), format!("> {}", s + 1), "", self.st.sel.1 == s, accent(), Act::Scene(s as u8)));
            for t in 0..TRACKS {
                let rgb = PAL[self.st.p.tracks[t].color as usize % 8];
                v.push(Wd { r: Rect::new(ox + 88 + t as i32 * 76, y, 72, 48), fixed: false, act: Some(Act::Clip(t as u8, s as u8)), look: Look::Cell { state: self.st.state(t, s), rgb } });
            }
        }
    }

    fn strip(&self, v: &mut Vec<Wd>, ox: i32, y: i32, w: i32) {
        let t = self.sel_track();
        let tr = &self.st.p.tracks[t];
        let cw = (w - 15) / 4;
        let items: [(&str, String, f32); 4] = [
            ("VOLUME", format!("{:.0}", tr.vol / 1.25 * 100.0), tr.vol / 1.25),
            ("PAN", format!("{:+.0}", tr.pan * 100.0), (tr.pan + 1.0) / 2.0),
            ("SEND A", format!("{:.0}", tr.send_a * 100.0), tr.send_a),
            ("SEND B", format!("{:.0}", tr.send_b * 100.0), tr.send_b),
        ];
        for (k, (l, val, f)) in items.into_iter().enumerate() {
            v.push(slider(Rect::new(ox + k as i32 * (cw + 5), y, cw, 48), l, val, f, PAL[tr.color as usize % 8], Act::Strip(k as u8)));
        }
    }

    fn p_fx(&self, v: &mut Vec<Wd>) {
        let ox = px(P_FX);
        let t = self.sel_track();
        self.chips(v, ox);
        let tr = &self.st.p.tracks[t];
        let sel = self.wide.fx_sel.min(SLOTS - 1);
        for k in 0..SLOTS {
            let r = Rect::new(ox, 104 + k as i32 * 52, 200, 48);
            let (label, right, bar) = match tr.fx.get(k) {
                Some(i) => (i.kind.label().to_string(), if i.on { String::new() } else { "BYPASSED".into() }, if i.kind.reduces() { Some((self.st.link.gr[t][k].get() / 18.0).clamp(0.0, 1.0)) } else { None }),
                None => ("EMPTY +".to_string(), String::new(), None),
            };
            let mut w = btn(r, label, right, k == sel, PAL[tr.color as usize % 8], Act::FxSlot(k as u8));
            if let Look::Btn { bar: b, .. } = &mut w.look {
                *b = bar;
            }
            v.push(w);
        }
        let rx = ox + 208;
        match tr.fx.get(sel) {
            None => {
                v.push(text(Rect::new(rx, 104, 496, 24), "ADD AN EFFECT TO THIS SLOT", Tone::Quiet, false));
                for (i, k) in Kind::ALL.iter().enumerate() {
                    v.push(btn(Rect::new(rx + (i as i32 % 4) * 126, 132 + (i as i32 / 4) * 52, 118, 48), k.label(), "", false, accent(), Act::FxAdd(i as u8)));
                }
            }
            Some(ins) => {
                v.push(text(Rect::new(rx, 104, 148, 48), ins.kind.label(), Tone::Plain, true));
                v.push(btn(Rect::new(rx + 152, 104, 96, 48), if ins.on { "ON" } else { "BYPASS" }, "", ins.on, accent(), Act::FxOn));
                v.push(btn(Rect::new(rx + 252, 104, 48, 48), "^", "", false, accent(), Act::FxMove(-1)));
                v.push(btn(Rect::new(rx + 304, 104, 48, 48), "v", "", false, accent(), Act::FxMove(1)));
                v.push(btn(Rect::new(rx + 356, 104, 140, 48), "REMOVE", "", false, accent(), Act::FxDel));
                let names = ins.kind.names();
                for k in 0..NPAR {
                    let r = Rect::new(rx + (k as i32 % 2) * 252, 160 + (k as i32 / 2) * 52, 244, 48);
                    v.push(slider(r, names[k], super::insert::show(ins.kind, k, ins.p[k]), ins.p[k], PAL[tr.color as usize % 8], Act::FxPar(k as u8)));
                }
                if ins.kind.takes_key() {
                    v.push(btn(Rect::new(rx, 268, 48, 48), "<", "", false, accent(), Act::FxKey(-1)));
                    v.push(text(Rect::new(rx + 52, 268, 300, 48), format!("KEY  {}", key_label(&ins.key)), Tone::Plain, false));
                    v.push(btn(Rect::new(rx + 356, 268, 48, 48), ">", "", false, accent(), Act::FxKey(1)));
                    if ins.kind.reduces() {
                        v.push(Wd { r: Rect::new(rx + 412, 268, 84, 48), fixed: false, act: None, look: Look::Meter { frac: (self.st.link.gr[t][sel].get() / 18.0).clamp(0.0, 1.0), label: "REDUCTION".into() } });
                    }
                }
            }
        }
        self.strip(v, rx, 320, 496);
    }

    fn p_mod(&self, v: &mut Vec<Wd>) {
        let ox = px(P_MOD);
        let cfg = &self.st.p.modm.cfg;
        let sel = self.wide.mod_sel.min(4);
        let learning = self.st.learning();
        for m in 0..N_BUILTIN {
            let y = 56 + m as i32 * 60;
            let live = self.st.link.mod_out[m].get();
            let bar = if m <= 2 { (live + 1.0) / 2.0 } else { live };
            let mut w = btn(Rect::new(ox, y, 160, 56), NAMES[m], short(&mod_summary(cfg, m), 14), m == sel, accent(), Act::ModSel(m as u8));
            if let Look::Btn { bar: b, .. } = &mut w.look {
                *b = Some(bar.clamp(0.0, 1.0));
            }
            v.push(w);
            v.push(btn(Rect::new(ox + 164, y, 56, 56), "LEARN", "", learning && m == sel, accent(), Act::ModLearn(m as u8)));
        }
        let rx = ox + 232;
        for (k, (name, val)) in mod_settings(cfg, sel).into_iter().enumerate() {
            let (c, r) = (k % 2, k / 2);
            let x = rx + c as i32 * 236;
            let y = 56 + r as i32 * 52;
            v.push(btn(Rect::new(x, y, 48, 48), "<", "", false, accent(), Act::ModSet(k as u8, -1)));
            v.push(text(Rect::new(x + 52, y, 132, 48), format!("{name} {val}"), Tone::Plain, false));
            v.push(btn(Rect::new(x + 188, y, 48, 48), ">", "", false, accent(), Act::ModSet(k as u8, 1)));
        }
        let mine: Vec<usize> = self.st.p.modm.routes.iter().enumerate().filter(|(_, r)| r.src == src_of(sel)).map(|(i, _)| i).collect();
        let pages = mine.len().div_ceil(ROUTE_ROWS).max(1);
        let page = self.wide.route_page.min(pages - 1);
        let head = if learning {
            "LEARN: MOVE A CONTROL OR AN APP INPUT".to_string()
        } else if mine.is_empty() {
            "NO ROUTES: PRESS LEARN, MOVE A CONTROL".to_string()
        } else {
            format!("{} GOES TO  ({})", NAMES[sel], mine.len())
        };
        v.push(text(Rect::new(rx, 164, 360, 28), head, Tone::Quiet, false));
        if pages > 1 {
            v.push(btn(Rect::new(rx + 372, 160, 100, 36), format!("PAGE {}/{}", page + 1, pages), "", false, accent(), Act::RoutePage));
        }
        for (row, &i) in mine.iter().skip(page * ROUTE_ROWS).take(ROUTE_ROWS).enumerate() {
            let r = &self.st.p.modm.routes[i];
            let y = 200 + row as i32 * 52;
            v.push(btn(Rect::new(rx, y, 188, 48), self.dst_label(&r.dst), "", false, accent(), Act::RouteLearn(i as u8)));
            v.push(slider(Rect::new(rx + 192, y, 200, 48), "DEPTH", format!("{:+.0}", r.depth * 100.0), (r.depth + 1.0) / 2.0, accent(), Act::RouteDepth(i as u8)));
            v.push(btn(Rect::new(rx + 396, y, 76, 48), "X", "", false, accent(), Act::RouteDel(i as u8)));
        }
    }

    pub fn arr_bars(&self) -> f64 {
        ZOOMS[self.wide.zoom.min(ZOOMS.len() - 1)]
    }

    fn p_arr(&self, v: &mut Vec<Wd>) {
        let ox = px(P_ARR);
        let st = &self.st;
        v.push(btn(Rect::new(ox, 56, 96, 48), "REC", "", st.arr_rec, REC, Act::ArrRec));
        v.push(btn(Rect::new(ox + 100, 56, 96, 48), "PLAY", "", st.arr_on.iter().any(|a| *a), accent(), Act::ArrPlay));
        v.push(btn(Rect::new(ox + 200, 56, 96, 48), "LOOP", "", st.p.loop_on, accent(), Act::ArrLoop));
        v.push(btn(Rect::new(ox + 304, 56, 56, 48), "-", "", false, accent(), Act::ArrZoom(-1)));
        v.push(btn(Rect::new(ox + 364, 56, 56, 48), "+", "", false, accent(), Act::ArrZoom(1)));
        v.push(btn(Rect::new(ox + 428, 56, 56, 48), "<", "", false, accent(), Act::ArrScroll(-1)));
        v.push(btn(Rect::new(ox + 488, 56, 56, 48), ">", "", false, accent(), Act::ArrScroll(1)));
        let bar = st.p.bar();
        let at = if bar > 0.0 { st.clock.beat_now() / bar } else { 0.0 };
        v.push(text(Rect::new(ox + 552, 56, 152, 48), format!("BAR {:.1}  {:.0} BARS", at + 1.0, self.arr_bars()), Tone::Quiet, false));
        v.push(Wd { r: Rect::new(ox + 60, 108, 644, 16), fixed: false, act: None, look: Look::Ruler });
        for t in 0..TRACKS {
            let y = 126 + t as i32 * 28;
            let tr = &st.p.tracks[t];
            v.push(btn(Rect::new(ox, y, 56, 26), format!("T{}", t + 1), "", t == self.wide.arr_lane.min(TRACKS - 1), PAL[tr.color as usize % 8], Act::ArrLane(t as u8)));
            v.push(Wd { r: Rect::new(ox + 60, y, 644, 26), fixed: false, act: None, look: Look::Lane { t: t as u8 } });
        }
    }

    fn sheet_w(&self, v: &mut Vec<Wd>) {
        match self.wide.sheet {
            Sheet::None => {}
            Sheet::Root => {
                let cell = |i: i32| Rect::new(16 + (i % 3) * 260, 68 + (i / 3) * 76, 248, 68);
                let items: [(&str, Proj); 9] = [
                    ("NEW PROJECT", Proj::New),
                    ("OPEN", Proj::OpenList),
                    ("SAVE", Proj::Save),
                    ("SAVE AS NEW", Proj::SaveNew),
                    ("EXPORT MIX", Proj::ExpMix),
                    ("EXPORT STEM", Proj::ExpStems),
                    ("EXPORT MIDI", Proj::ExpMidi),
                    ("CLASSIC VIEW", Proj::Classic),
                    ("CLOSE", Proj::Close),
                ];
                for (i, (l, p)) in items.into_iter().enumerate() {
                    v.push(fixed(btn(cell(i as i32), l, "", false, accent(), Act::P(p))));
                }
                v.push(fixed(text(Rect::new(16, 300, 768, 28), "THE PROJECT'S NAME OPENS THIS SHEET WHEN YOU HOLD IT", Tone::Quiet, false)));
            }
            Sheet::Open => {
                let per = 8;
                let pages = self.wide.projects.len().div_ceil(per).max(1);
                let page = self.wide.open_page.min(pages - 1);
                for (k, name) in self.wide.projects.iter().skip(page * per).take(per).enumerate() {
                    let r = Rect::new(16 + (k as i32 % 2) * 388, 68 + (k as i32 / 2) * 56, 380, 52);
                    v.push(fixed(btn(r, short(name, 30), "", false, accent(), Act::P(Proj::Open(page as u8 * per as u8 + k as u8)))));
                }
                if self.wide.projects.is_empty() {
                    v.push(fixed(text(Rect::new(16, 68, 768, 52), "NO PROJECTS ON THE CARD YET", Tone::Quiet, false)));
                }
                v.push(fixed(btn(Rect::new(16, 304, 120, 52), "BACK", "", false, accent(), Act::P(Proj::Back))));
                v.push(fixed(btn(Rect::new(144, 304, 96, 52), "<", "", false, accent(), Act::P(Proj::OpenPage(-1)))));
                v.push(fixed(text(Rect::new(244, 304, 120, 52), format!("PAGE {}/{}", page + 1, pages), Tone::Plain, false)));
                v.push(fixed(btn(Rect::new(368, 304, 96, 52), ">", "", false, accent(), Act::P(Proj::OpenPage(1)))));
            }
        }
    }

    /// Every widget on the canvas now (what is drawn and what a touch can land on), canvas coordinates except the
    /// `fixed` ones (header, project sheet), which are window coordinates.
    pub fn widgets(&self) -> Vec<Wd> {
        let mut v = Vec::new();
        self.head(&mut v);
        if self.wide.sheet != Sheet::None {
            self.sheet_w(&mut v);
            return v;
        }
        self.p_source(&mut v);
        self.p_loops(&mut v);
        self.p_fx(&mut v);
        self.p_mod(&mut v);
        self.p_arr(&mut v);
        v
    }

    // -------------------------------------------------------------- painting

    /// The 800 x 432 window of the canvas at `view_x`, RGBA, without the shell's edge strips and slider.
    pub fn paint_at(&mut self, view_x: i32) -> Vec<u8> {
        let ws = self.widgets();
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(ui_kit::BG);
        let beat = self.st.clock.beat_now();
        for w in &ws {
            let r = if w.fixed { w.r } else { Rect::new(w.r.x - view_x, w.r.y, w.r.w, w.r.h) };
            if r.x >= W || r.x + r.w <= 0 {
                continue;
            }
            match &w.look {
                Look::Btn { label, right, on, rgb, bar } => self.button(&mut c, r, label, right, *on, *rgb, *bar),
                Look::Slider { label, value, frac, rgb } => {
                    ui_kit::tile(&mut c, r.x, r.y, r.w, r.h, 8.0, ui_kit::TILE);
                    let fw = ((r.w as f32 * frac.clamp(0.0, 1.0)) as i32).max(if *frac > 0.0 { 10 } else { 0 });
                    if fw > 0 {
                        ui_kit::tile(&mut c, r.x, r.y, fw.min(r.w), r.h, 8.0, mix(fill(), *rgb, 0.25));
                        c.rect(r.x + 3, r.y + r.h - 3, (fw.min(r.w) - 6).max(0), 3, *rgb);
                    }
                    draw_text(&mut c, label, r.x + 10, r.y + 20, Face::R14, ui_kit::DIM, -1, 1.0);
                    draw_text(&mut c, value, r.x + r.w - 10, r.y + 38, Face::S14, ui_kit::INK, 1, 1.0);
                }
                Look::Text { s, tone, big } => {
                    let rgb = match tone {
                        Tone::Plain => ui_kit::INK,
                        Tone::Accent => accent(),
                        Tone::Quiet => ui_kit::DIM,
                    };
                    if *big {
                        let centre = r.w < 120;
                        draw_text(&mut c, s, if centre { r.x + r.w / 2 } else { r.x }, r.y + r.h / 2 + 8, Face::C24, rgb, if centre { 0 } else { -1 }, 1.0);
                    } else {
                        let per = (r.w / 8).max(1) as usize;
                        let ls = lines(s, per);
                        let n = ls.len().min(((r.h / 18).max(1)) as usize);
                        let y0 = r.y + (r.h - n as i32 * 18) / 2 + 14;
                        for (i, l) in ls.iter().take(n).enumerate() {
                            draw_text(&mut c, l, r.x, y0 + i as i32 * 18, Face::M14, rgb, -1, 1.0);
                        }
                    }
                }
                Look::Cell { state, rgb } => self.cell(&mut c, r, *state, *rgb, beat),
                Look::Meter { frac, label } => {
                    ui_kit::tile(&mut c, r.x, r.y, r.w, r.h, 8.0, ui_kit::TILE);
                    let fw = (r.w as f32 * frac.clamp(0.0, 1.0)) as i32;
                    c.rect(r.x, r.y + r.h - 6, fw, 6, accent());
                    draw_text(&mut c, label, r.x + r.w / 2, r.y + 24, Face::R14, ui_kit::DIM, 0, 1.0);
                }
                Look::Ruler => self.ruler(&mut c, r),
                Look::Lane { t } => self.lane(&mut c, r, *t as usize, beat),
            }
        }
        c.px
    }

    /// The window at rest on panel `at` (the launcher picture and the verify pictures).
    pub fn paint_rest(&mut self, panel: usize) -> Vec<u8> {
        let x = SPEC.rest_offset(panel, W).round() as i32;
        self.paint_at(x)
    }

    fn button(&self, c: &mut Canvas, r: Rect, label: &str, right: &str, on: bool, rgb: u32, bar: Option<f32>) {
        ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, if on { fill() } else { ui_kit::TILE });
        if on {
            c.rect(r.x + 3, r.y + r.h - 3, (r.w - 6).max(0), 3, rgb);
        }
        let ink = if on { ui_kit::INK } else { ui_kit::SOFT };
        let face = if r.w < 120 && (label.chars().count() <= 1 || (label.len() == 2 && label.starts_with('T'))) { Face::C24 } else { Face::M14 };
        if right.is_empty() {
            let base = if face == Face::C24 { r.y + r.h / 2 + 8 } else { r.y + r.h / 2 + 5 };
            draw_text(c, label, r.x + r.w / 2, base, face, ink, 0, 1.0);
        } else {
            draw_text(c, label, r.x + r.w / 2, r.y + r.h / 2 - 2, Face::S14, ink, 0, 1.0);
            draw_text(c, right, r.x + r.w / 2, r.y + r.h / 2 + 15, Face::R14, ui_kit::DIM, 0, 1.0);
        }
        if let Some(b) = bar {
            c.rect(r.x + 6, r.y + r.h - 6, ((r.w - 12) as f32 * b.clamp(0.0, 1.0)) as i32, 3, rgb);
        }
    }

    fn cell(&self, c: &mut Canvas, r: Rect, state: u8, rgb: u32, beat: f64) {
        let (fill, mark) = match state {
            PLAYING | STOP_QUEUED => (rgb, 2),
            RECORDING => (REC, 3),
            QUEUED | REC_QUEUED => (mix(ui_kit::TILE, rgb, 0.45), 1),
            STOPPED => (mix(ui_kit::TILE, rgb, 0.3), 1),
            _ => (ui_kit::TILE, 0),
        };
        ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, fill);
        let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
        let dark = 0x101010;
        match mark {
            1 => tri(c, cx, cy, 16, if state == STOPPED { ui_kit::INK } else if (beat * 2.0) as i64 % 2 == 0 { ui_kit::INK } else { ui_kit::DIM }),
            2 => {
                c.rect(cx - 7, cy - 8, 5, 16, dark);
                c.rect(cx + 2, cy - 8, 5, 16, dark);
            }
            3 => c.circle(cx as f32, cy as f32, 8.0, ui_kit::INK),
            _ => c.rect(cx - 3, cy - 1, 6, 2, ui_kit::LINE2),
        }
    }

    fn ruler(&self, c: &mut Canvas, r: Rect) {
        let n = self.arr_bars();
        let per = r.w as f64 / n;
        let step = if n <= 16.0 { 1 } else if n <= 32.0 { 2 } else { 4 };
        let first = self.wide.scroll.floor() as i64;
        let mut b = first - first.rem_euclid(step);
        while (b as f64) < self.wide.scroll + n {
            let x = r.x + ((b as f64 - self.wide.scroll) * per) as i32;
            if x >= r.x && x < r.x + r.w - 20 {
                c.rect(x, r.y + 10, 1, 6, ui_kit::TICK);
                draw_text(c, &format!("{}", b + 1), x + 3, r.y + 12, Face::R14, ui_kit::DIM, -1, 1.0);
            }
            b += step;
        }
    }

    fn lane(&self, c: &mut Canvas, r: Rect, t: usize, beat: f64) {
        ui_kit::tile(c, r.x, r.y, r.w, r.h, 4.0, ui_kit::TILE);
        let bar = self.st.p.bar();
        if bar <= 0.0 {
            return;
        }
        let n = self.arr_bars();
        let per = r.w as f64 / n;
        let rgb = PAL[self.st.p.tracks[t].color as usize % 8];
        for a in &self.st.p.tracks[t].arr {
            let (s, e) = (a.start / bar - self.wide.scroll, (a.start + a.len) / bar - self.wide.scroll);
            if e <= 0.0 || s >= n {
                continue;
            }
            let x0 = r.x + (s.max(0.0) * per) as i32;
            let x1 = r.x + (e.min(n) * per) as i32;
            c.rrect(x0, r.y + 2, (x1 - x0 - 1).max(2), r.h - 4, 3.0, rgb);
        }
        let p = beat / bar - self.wide.scroll;
        if (0.0..n).contains(&p) && self.st.clock.running() {
            c.rect(r.x + (p * per) as i32, r.y, 2, r.h, ui_kit::INK);
        }
    }

    // -------------------------------------------------------------- touching

    /// A finger at window (x, y), the view at `view_x` when it came down; `(-1, -1)` is the lift. True when the press
    /// landed on a control (the finger then belongs to it, even while the view moves).
    pub fn pointer_at(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        if x < 0.0 || y < 0.0 {
            self.wide.title_down = None;
            let was = self.wide.drag.take().is_some();
            let down = std::mem::replace(&mut self.wide.down, false);
            return was || down;
        }
        if let Some((r, a)) = self.wide.drag.clone() {
            let cx = x + self.wide.view;
            self.drag_to(r, &a, cx);
            return true;
        }
        if self.wide.down {
            return false;
        }
        self.wide.down = true;
        self.wide.view = view_x;
        self.press(x, y)
    }

    fn press(&mut self, x: f32, y: f32) -> bool {
        let ws = self.widgets();
        let modal = self.wide.sheet != Sheet::None;
        for w in ws.iter().rev() {
            let cx = if w.fixed { x } else { x + self.wide.view };
            if !w.r.contains(cx, y) {
                continue;
            }
            let Some(a) = w.act.clone() else { continue };
            if matches!(w.look, Look::Slider { .. }) {
                self.wide.drag = Some((w.r, a.clone()));
                self.drag_to(w.r, &a, cx);
                return true;
            }
            self.act(a);
            return true;
        }
        modal
    }

    fn drag_to(&mut self, r: Rect, a: &Act, cx: f32) {
        let f = ((cx - r.x as f32) / r.w.max(1) as f32).clamp(0.0, 1.0);
        let t = self.sel_track();
        match a {
            Act::Strip(k) => {
                self.wide.dial = Some(Dial::Strip(*k));
                match k {
                    0 => self.st.set_vol(t, f * 1.25),
                    1 => self.st.set_pan(t, f * 2.0 - 1.0),
                    2 => self.st.set_send(t, 0, f),
                    _ => self.st.set_send(t, 1, f),
                }
            }
            Act::FxPar(k) => {
                self.wide.dial = Some(Dial::Fx(*k));
                self.st.set_insert_param(t, self.wide.fx_sel, *k as usize, f);
            }
            Act::RouteDepth(i) => {
                self.wide.dial = Some(Dial::Route(*i));
                self.st.set_route_depth(*i as usize, f * 2.0 - 1.0);
            }
            _ => {}
        }
    }

    /// One tap's effect (also what the pictures and the tests press).
    pub fn act(&mut self, a: Act) {
        let t = self.sel_track();
        match a {
            Act::Title => self.wide.title_down = Some(std::time::Instant::now()),
            Act::Play => self.st.toggle_play(),
            Act::StopAll => self.st.stop_all(),
            Act::Bpm(d) => self.st.set_bpm(self.st.p.bpm + d as f64),
            Act::Track(n) => {
                self.st.sel.0 = (n as usize).min(TRACKS - 1);
                self.st.follow_live_route();
                self.wide.dial = None;
            }
            Act::Cat(c) => {
                self.wide.cat = (c as usize).min(CATS.len() - 1);
                self.wide.src_page = 0;
            }
            Act::SrcPage(d) => {
                let pages = self.sources(self.wide.cat).len().div_ceil(SRC_PAGE).max(1) as i32;
                self.wide.src_page = (self.wide.src_page as i32 + d as i32).rem_euclid(pages) as usize;
            }
            Act::Src(k) => {
                let list = self.sources(self.wide.cat);
                let pages = list.len().div_ceil(SRC_PAGE).max(1);
                let page = self.wide.src_page.min(pages - 1);
                if let Some(s) = list.get(page * SRC_PAGE + k as usize).cloned() {
                    self.pick(t, s);
                }
            }
            Act::Clip(tr, s) => {
                self.st.tap_slot(tr as usize, s as usize);
            }
            Act::Scene(s) => self.st.launch_scene(s as usize),
            Act::ScenePage => self.wide.scene_page = (self.wide.scene_page + 1) % SCENES.div_ceil(SCENE_ROWS),
            Act::TrackHead(n) => {
                if n as usize == t {
                    self.st.stop_track(t);
                } else {
                    self.act(Act::Track(n));
                }
            }
            Act::FxSlot(k) => {
                self.wide.fx_sel = (k as usize).min(SLOTS - 1);
                self.wide.dial = None;
            }
            Act::FxAdd(i) => {
                let sel = self.wide.fx_sel;
                if sel >= self.st.p.tracks[t].fx.len() {
                    if let Some(k) = Kind::ALL.get(i as usize) {
                        if let Some(at) = self.st.add_insert(t, *k) {
                            self.wide.fx_sel = at;
                        }
                    }
                }
            }
            Act::FxOn => {
                self.st.toggle_insert(t, self.wide.fx_sel);
            }
            Act::FxMove(d) => {
                let sel = self.wide.fx_sel;
                if self.st.move_insert(t, sel, d as i32) {
                    self.wide.fx_sel = (sel as i32 + d as i32).clamp(0, SLOTS as i32 - 1) as usize;
                }
            }
            Act::FxDel => {
                let sel = self.wide.fx_sel;
                if self.st.remove_insert(t, sel) {
                    self.wide.fx_sel = sel.min(self.st.p.tracks[t].fx.len().saturating_sub(1));
                }
            }
            Act::FxKey(d) => {
                let sel = self.wide.fx_sel;
                if let Some(ins) = self.st.p.tracks[t].fx.get(sel).cloned() {
                    let opts = self.key_options(t);
                    let cur = opts.iter().position(|k| *k == ins.key).unwrap_or(0) as i32;
                    let next = opts[(cur + d as i32).rem_euclid(opts.len() as i32) as usize].clone();
                    self.st.set_insert_key(t, sel, next);
                }
            }
            Act::ModSel(m) => {
                self.wide.mod_sel = (m as usize).min(4);
                self.wide.route_page = 0;
                self.wide.dial = None;
            }
            Act::ModLearn(m) => {
                self.wide.mod_sel = (m as usize).min(4);
                if self.st.learning() {
                    self.st.learn_cancel();
                } else {
                    self.st.learn_start(src_of(m as usize), None);
                }
            }
            Act::ModSet(k, d) => {
                let m = self.wide.mod_sel.min(4);
                self.st.set_mod_cfg(|c| step_mod(c, m, k as usize, d));
            }
            Act::RoutePage => {
                let n = self.st.p.modm.routes.iter().filter(|r| r.src == src_of(self.wide.mod_sel)).count();
                self.wide.route_page = (self.wide.route_page + 1) % n.div_ceil(ROUTE_ROWS).max(1);
            }
            Act::RouteLearn(i) => {
                if let Some(r) = self.st.p.modm.routes.get(i as usize) {
                    let src = r.src.clone();
                    self.st.learn_start(src, Some(i as usize));
                }
            }
            Act::RouteDel(i) => {
                self.st.remove_route(i as usize);
                self.wide.dial = None;
            }
            Act::ArrRec => {
                let on = !self.st.arr_rec;
                self.st.set_arr_record(on);
            }
            Act::ArrPlay => self.st.arr_play(),
            Act::ArrLoop => self.st.toggle_loop(),
            Act::ArrZoom(d) => self.wide.zoom = (self.wide.zoom as i32 + d as i32).clamp(0, ZOOMS.len() as i32 - 1) as usize,
            Act::ArrScroll(d) => self.wide.scroll = (self.wide.scroll + d as f64 * self.arr_bars() / 2.0).max(0.0),
            Act::ArrLane(n) => {
                self.wide.arr_lane = (n as usize).min(TRACKS - 1);
                self.st.sel.0 = self.wide.arr_lane;
            }
            Act::P(p) => self.project(p),
            Act::FxPar(_) | Act::Strip(_) | Act::RouteDepth(_) => {}
        }
    }

    fn pick(&mut self, t: usize, s: Src) {
        match s {
            Src::Nothing => self.st.pick_source(t, None, None),
            Src::Inst { idx, owner, .. } => {
                let tap = self.st.bus.owned_indices(&owner).first().map(|i| self.st.bus.source_name(*i));
                self.st.pick_source(t, Some(idx), tap);
            }
            Src::Audio { name } => {
                if self.st.p.tracks[t].kind != TrackKind::Audio {
                    self.st.set_kind(t, TrackKind::Audio);
                }
                self.st.p.tracks[t].input = Some(name.clone());
                self.st.dirty = true;
                self.st.sync_inputs(t);
                self.st.status = format!("Track {} records {name}", t + 1);
            }
        }
    }

    fn project(&mut self, p: Proj) {
        match p {
            Proj::New => {
                self.st.new_project();
                self.wide.sheet = Sheet::None;
            }
            Proj::OpenList => {
                self.wide.projects = self.st.project_list();
                self.wide.open_page = 0;
                self.wide.sheet = Sheet::Open;
            }
            Proj::Open(i) => {
                if let Some(n) = self.wide.projects.get(i as usize).cloned() {
                    self.st.load_project(&n);
                }
                self.wide.sheet = Sheet::None;
            }
            Proj::OpenPage(d) => {
                let pages = self.wide.projects.len().div_ceil(8).max(1) as i32;
                self.wide.open_page = (self.wide.open_page as i32 + d as i32).rem_euclid(pages) as usize;
            }
            Proj::Save => {
                self.st.save_project();
                self.wide.sheet = Sheet::None;
            }
            Proj::SaveNew => {
                self.st.save_as_new();
                self.wide.sheet = Sheet::None;
            }
            Proj::ExpMix => {
                self.st.export_audio(persist::Render::Mixdown);
                self.wide.sheet = Sheet::None;
            }
            Proj::ExpStems => {
                let t = self.sel_track();
                self.st.export_audio(persist::Render::Stem(t));
                self.wide.sheet = Sheet::None;
            }
            Proj::ExpMidi => {
                let (t, s) = self.st.sel;
                self.st.export_midi(t, s);
                self.wide.sheet = Sheet::None;
            }
            Proj::Classic => {
                self.wide.sheet = Sheet::None;
                self.wide.on = false;
                let v = View::Session;
                self.ui.set_view(&mut self.st, v);
            }
            Proj::Back => self.wide.sheet = Sheet::Root,
            Proj::Close => self.wide.sheet = Sheet::None,
        }
    }

    /// Each frame: a held press on the project's name that has lasted long enough opens the sheet.
    pub(super) fn wide_tick(&mut self) {
        if let Some(t0) = self.wide.title_down {
            if t0.elapsed().as_millis() >= LONG_PRESS_MS {
                self.wide.title_down = None;
                self.wide.drag = None;
                self.wide.sheet = Sheet::Root;
            }
        }
    }

    /// The D-pad and SELECT in the wide face. Left and right turn the focused dial and hop a panel only when it is
    /// at its end (or none is focused); up and down pick the track; L1 + left / right is the tempo, as everywhere.
    pub(super) fn wide_keys(&mut self, input: &Input) {
        let (dx, dy) = (input.nav_x, input.navigation_steps);
        if self.wide.sheet != Sheet::None {
            if dx != 0 || dy != 0 || input.knob1_press {
                // the sheet is a touch screen: any key closes it
                if input.knob1_press || dy != 0 {
                    self.wide.sheet = Sheet::None;
                }
            }
            return;
        }
        if input.knob1_press {
            let (t, s) = self.st.sel;
            self.st.tap_slot(t, s);
        }
        if input.shoulders[0] && dx != 0 {
            self.st.set_bpm(self.st.p.bpm + dx as f64);
            return;
        }
        if dy != 0 {
            let t = (self.sel_track() as i32 + dy.signum()).rem_euclid(TRACKS as i32) as usize;
            self.act(Act::Track(t as u8));
        }
        if dx != 0 {
            let d = dx.signum();
            if !self.turn_dial(d) {
                self.wide.hop = d;
            }
        }
    }

    /// Turns the focused dial one notch; false when there is none or it is already at its end that way.
    fn turn_dial(&mut self, d: i32) -> bool {
        let t = self.sel_track();
        let step = 0.02 * d as f32;
        match self.wide.dial {
            Some(Dial::Fx(k)) => {
                let sel = self.wide.fx_sel;
                let Some(v) = self.st.p.tracks[t].fx.get(sel).map(|i| i.p[k as usize]) else { return false };
                let n = (v + step).clamp(0.0, 1.0);
                if (n - v).abs() < 1e-6 {
                    return false;
                }
                self.st.set_insert_param(t, sel, k as usize, n);
                true
            }
            Some(Dial::Route(i)) => {
                let Some(v) = self.st.p.modm.routes.get(i as usize).map(|r| r.depth) else { return false };
                let n = (v + step * 2.0).clamp(-1.0, 1.0);
                if (n - v).abs() < 1e-6 {
                    return false;
                }
                self.st.set_route_depth(i as usize, n);
                true
            }
            Some(Dial::Strip(k)) => {
                let tr = &self.st.p.tracks[t];
                let (v, lo, hi) = match k {
                    0 => (tr.vol, 0.0, 1.25),
                    1 => (tr.pan, -1.0, 1.0),
                    2 => (tr.send_a, 0.0, 1.0),
                    _ => (tr.send_b, 0.0, 1.0),
                };
                let n = (v + step * (hi - lo)).clamp(lo, hi);
                if (n - v).abs() < 1e-6 {
                    return false;
                }
                match k {
                    0 => self.st.set_vol(t, n),
                    1 => self.st.set_pan(t, n),
                    2 => self.st.set_send(t, 0, n),
                    _ => self.st.set_send(t, 1, n),
                }
                true
            }
            None => false,
        }
    }

    pub fn wide_hint(&self) -> String {
        if self.wide.sheet != Sheet::None {
            return "TOUCH A BUTTON \u{B7} SELECT CLOSE".into();
        }
        "\u{25C0}\u{25B6} TURN DIAL OR HOP PANEL \u{B7} \u{2191}\u{2193} TRACK \u{B7} SELECT LAUNCH \u{B7} L1+\u{25C0}\u{25B6} TEMPO".into()
    }

    // -------------------------------------------------------------- for the pictures and the tests

    /// Presses (and optionally lifts) the first widget that does `act`, with the view at rest on `panel`.
    pub fn preview_tap(&mut self, act: &Act, panel: usize, release: bool) -> bool {
        let Some(w) = self.widgets().into_iter().find(|w| w.act.as_ref() == Some(act)) else { return false };
        let off = SPEC.rest_offset(panel, W);
        let (cx, cy) = w.r.center();
        let x = if w.fixed { cx } else { cx - off };
        self.pointer_at(x, cy, off);
        if release {
            self.pointer_at(-1.0, -1.0, off);
        }
        true
    }

    pub fn preview_panel(&mut self, panel: usize) {
        self.wide.focus = Some(panel.min(P_ARR));
    }
}
