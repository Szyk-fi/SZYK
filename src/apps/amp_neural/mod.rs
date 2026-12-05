//! Neural Amp: a guitar rig for the handheld. The input is the Rove's audio-in (a guitar into the line input, or any
//! app's output, or a built-in test guitar), and the rig is
//!
//!   input trim -> noise gate -> boost -> pre-EQ -> AMP -> post-EQ -> CABINET -> delay -> reverb -> output
//!
//! * The AMP is either one of four built-in physical models (a clean amp, a crunch amp, a high-gain amp, a bass amp:
//!   tube-stage waveshapers with a voiced tone stack, a power amp with sag, optional 2x/4x oversampling), or a neural
//!   capture loaded from the card: a Neural Amp Modeler `.nam` file (WaveNet or LSTM) or an AIDA-X / RTNeural `.json`
//!   model (dense, LSTM and GRU layers). The inference code is written for this app (see `neural.rs` for why it is not
//!   tract) and runs sample by sample on the audio thread without allocating.
//! * The CABINET is partitioned-FFT convolution of two impulse responses (microphones A and B, blended), with low and
//!   high cut. Built-in cabinets are synthesised filter models; `.wav` IRs come from the card.
//! * Everything on the faceplate has a ModBus input (MIDI Learn can map any CC to any knob); the switches have gate
//!   inputs (footswitches).
//! * Three scenes (A, B, C) hold every setting up to the output level; a rig is the three scenes plus the model and IR
//!   files, saved as JSON on the card.
//!
//! Card layout: captures in `nam/` and its sub-folders (and the older `amp/models/`), cabinet IRs in `nam/ir/`,
//! `amp/irs/` or `irs/`, rigs in `amp/rigs/*.json`. Two small models ship in `assets/amp/models` (the FACTORY group).
//! The LIBRARY view (`library.rs`) lists every capture on the card with its facts, a cost estimate against the real-time
//! budget, search, filters, favourites and recents; a capture that does not fit is refused with the reason, a file the
//! core cannot run stays in the list marked UNSUPPORTED or CORRUPT.
//!
//! Controls: pads 1-3 scenes A/B/C, 4 bypass, 5-8 views (amp, cabinet, effects, chain), 9 boost, 10 gate, 11 delay, 12
//! reverb, 13/14 previous/next rig, 15 tuner, 16 cabinet on/off. Knob 1 (or up/down) moves between controls, knob 2 (or
//! left/right) turns the one in focus, pressing it resets it, pressing knob 1 changes view, R1 opens the full settings
//! list. Every knob can also be dragged on the touch screen.

mod amps;
mod cab;
mod dsp;
mod engine;
mod fx;
mod library;
mod nam;
pub(crate) mod neural;
mod params;
mod rigs;
mod rtn;
/// The slide (look #3 "Kurvan"): `new()` sets it; the older tests clear it and stay on the play view.
pub mod slide;
pub(crate) mod testsig;
pub(crate) mod tuner;
#[cfg(test)]
mod tests;
mod ui;

use crate::app::{App, DawExtra, Input, RowShape, SlintExtra};
use crate::apps::sd_browser::sd_root;
use crate::apps::voice_kit::{hardware_input, Table};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::display::FrameBuffer;
use crate::mixer_bus::MixerBus;
use crate::modbus::{GateJack, ModBus};
use crate::util::AtomicF32;
use engine::{Proc, Shared, TEST_INPUT};
use params::*;
use rigs::Rig;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

pub const NAME: &str = "Neural Amp";
pub const ID: &str = "amp_neural";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Amp,
    Cab,
    Fx,
    Chain,
    Rig,
    Library,
    Tuner,
}

pub const VIEWS: [(View, &str); 7] = [(View::Amp, "AMP"), (View::Cab, "CAB"), (View::Fx, "FX"), (View::Chain, "CHAIN"), (View::Rig, "RIG"), (View::Library, "LIBRARY"), (View::Tuner, "TUNER")];

/// Something the focus can sit on and the knobs can turn: a setting or one of the file/source pickers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ctl {
    P(usize),
    Input,
    Scene,
    Rig,
    Model,
    IrA,
    IrB,
}

const AMP_CTLS: [Ctl; 20] = [
    Ctl::P(P_IN_TRIM),
    Ctl::P(P_GATE),
    Ctl::P(P_GAIN),
    Ctl::P(P_BASS),
    Ctl::P(P_MID),
    Ctl::P(P_TREBLE),
    Ctl::P(P_PRES),
    Ctl::P(P_MASTER),
    Ctl::P(P_AMP),
    Ctl::P(P_BOOST_ON),
    Ctl::P(P_EQPOS),
    Ctl::P(P_OS),
    Ctl::P(P_LEVEL_MATCH),
    Ctl::P(P_BOOST_LVL),
    Ctl::P(P_BOOST_TIGHT),
    Ctl::P(P_SAG),
    Ctl::P(P_AMP_IN),
    Ctl::P(P_AMP_OUT),
    Ctl::P(P_GATE_REL),
    Ctl::Model,
];
const CAB_CTLS: [Ctl; 9] = [Ctl::P(P_CAB_ON), Ctl::P(P_CAB), Ctl::IrA, Ctl::IrB, Ctl::P(P_MIC), Ctl::P(P_LOW_CUT), Ctl::P(P_HIGH_CUT), Ctl::P(P_CAB_LEVEL), Ctl::P(P_OUT)];
const FX_CTLS: [Ctl; 10] = [
    Ctl::P(P_DLY_ON),
    Ctl::P(P_DLY_TIME),
    Ctl::P(P_DLY_FB),
    Ctl::P(P_DLY_TONE),
    Ctl::P(P_DLY_MIX),
    Ctl::P(P_REV_ON),
    Ctl::P(P_REV_DECAY),
    Ctl::P(P_REV_DAMP),
    Ctl::P(P_REV_PRE),
    Ctl::P(P_REV_MIX),
];
const CHAIN_CTLS: [Ctl; 9] = [Ctl::Input, Ctl::P(P_GATE), Ctl::P(P_BOOST_ON), Ctl::P(P_EQPOS), Ctl::P(P_AMP), Ctl::P(P_CAB_ON), Ctl::P(P_DLY_ON), Ctl::P(P_REV_ON), Ctl::P(P_OUT)];
const RIG_CTLS: [Ctl; 6] = [Ctl::Rig, Ctl::Scene, Ctl::Model, Ctl::P(P_LEVEL_MATCH), Ctl::Input, Ctl::P(P_BYPASS)];
const LIB_CTLS: [Ctl; 1] = [Ctl::Model];
const TUNER_CTLS: [Ctl; 2] = [Ctl::P(P_REF), Ctl::P(P_TUNER_MUTE)];

pub fn controls(v: View) -> &'static [Ctl] {
    match v {
        View::Amp => &AMP_CTLS,
        View::Cab => &CAB_CTLS,
        View::Fx => &FX_CTLS,
        View::Chain => &CHAIN_CTLS,
        View::Rig => &RIG_CTLS,
        View::Library => &LIB_CTLS,
        View::Tuner => &TUNER_CTLS,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InputSel {
    Auto,
    Test,
    Bus(usize),
}

/// What the cabinet view shows of the loaded IR pair.
#[derive(Clone, Default)]
pub struct CabView {
    pub name_a: String,
    pub name_b: String,
    pub curve_a: Vec<f32>,
    pub curve_b: Vec<f32>,
    pub length_a: usize,
    pub length_b: usize,
}

enum Msg {
    Scan { gen: u32, r: library::Scan },
    Model { gen: u32, r: Result<Box<neural::Loaded>, String> },
    Cab { gen: u32, r: Result<Box<cab::CabSet>, String> },
}

pub struct AmpApp {
    sh: Arc<Shared>,
    bus: Arc<AudioBus>,
    own: usize,
    mixer_gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    cv: Vec<Arc<AtomicF32>>,
    gates: Vec<GateJack>,
    scene_jacks: Vec<GateJack>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    taken: bool,
    // user interface state
    view: View,
    menu: bool,
    row: usize,
    focus: usize,
    scenes: [[i32; SCENE_PARAMS]; 3],
    scene: usize,
    rig_name: String,
    factory: Vec<Rig>,
    rig_files: Vec<PathBuf>,
    rig_sel: usize,
    /// The captures that can be loaded, in library order; `model_sel` is 1-based into it (0 = none).
    models: Vec<PathBuf>,
    model_sel: usize,
    lib: library::Library,
    query: library::Query,
    /// Indices into `lib.entries` for the current query, `lib_sel` the highlighted one (an index into this list).
    rows: Vec<usize>,
    lib_sel: usize,
    scan_gen: u32,
    scanning: bool,
    kb_open: bool,
    kb_cur: usize,
    model_info: Option<neural::Info>,
    model_msg: String,
    irs: Vec<PathBuf>,
    ir_a: usize,
    ir_b: usize,
    cab_view: Option<CabView>,
    cab_key: (i32, usize, usize, i32),
    rx: Receiver<Msg>,
    tx: Sender<Msg>,
    gen_model: u32,
    gen_cab: u32,
    input_sel: InputSel,
    rigs_sub: String,
    prev_pad: [bool; 16],
    ticks: u32,
    pitch: Option<tuner::Pitch>,
    cents: f32,
    tuner_buf: Vec<f32>,
    status: String,
    status_age: u32,
    hits: Vec<ui::Hit>,
    drag: Option<(Ctl, f32, f32)>,
    down: bool,
    auto_model_tried: bool,
    sd: PathBuf,
    /// The slide (`slide.rs`); `None`: the play view and its menu.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    /// The slide screen the views last followed.
    slide_sc: usize,
}

fn scan(dirs: &[PathBuf], exts: &[&str]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let ok = p.extension().map(|x| exts.iter().any(|w| x.eq_ignore_ascii_case(w))).unwrap_or(false);
            let name_ok = p.file_name().map(|n| !n.to_string_lossy().starts_with('.')).unwrap_or(false);
            if ok && name_ok && p.is_file() && !out.iter().any(|q| q.file_name() == p.file_name()) {
                out.push(p);
            }
        }
    }
    out.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    out.truncate(64);
    out
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// The pair of impulse responses for a cabinet choice: a built-in cabinet (both microphones synthesised) or the user's
/// `.wav` files (IR B defaults to IR A, IR A to the first built-in cabinet).
fn build_cab(cabi: usize, pa: Option<&Path>, pb: Option<&Path>, rate: f32) -> Result<Box<cab::CabSet>, String> {
    if cabi < cab::CAB_NAMES.len() {
        let (a, b) = (cab::builtin_ir(cabi, 0, rate), cab::builtin_ir(cabi, 1, rate));
        return Ok(Box::new(cab::CabSet::new(&format!("{} close", cab::CAB_NAMES[cabi]), &a, &format!("{} off-axis", cab::CAB_NAMES[cabi]), &b, rate)));
    }
    let (ia, na) = match pa {
        Some(p) => (cab::load_wav(p, rate)?, stem(p)),
        None => (cab::builtin_ir(0, 0, rate), "1x12 Open close".to_string()),
    };
    let (ib, nb) = match pb {
        Some(p) => (cab::load_wav(p, rate)?, stem(p)),
        None => (ia.clone(), na.clone()),
    };
    Ok(Box::new(cab::CabSet::new(&na, &ia, &nb, &ib, rate)))
}

fn bundled() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("amp")
}

impl AmpApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let bus_out = bus.register(NAME);
        let own = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let mixer_gain = mixer.register(NAME, &modbus);
        let cv = CV_PARAMS.iter().map(|p| modbus.register(&format!("{NAME}: {}", DEFS[*p].label))).collect();
        let gates = GATE_PARAMS.iter().map(|(_, n)| GateJack::register(&modbus, &format!("{NAME}: {n}"))).collect();
        let scene_jacks = ["Scene A", "Scene B", "Scene C"].iter().map(|n| GateJack::register(&modbus, &format!("{NAME}: {n}"))).collect();
        let (tx, rx) = channel();
        let sd = sd_root();
        let mut a = AmpApp {
            sh: Arc::new(Shared::new()),
            bus,
            own,
            mixer_gain,
            cv,
            gates,
            scene_jacks,
            bus_out,
            taken: false,
            view: View::Amp,
            menu: false,
            row: 0,
            focus: 2,
            scenes: Rig::new("").scenes,
            scene: 0,
            rig_name: "Clean Sparkle".into(),
            factory: rigs::factory(),
            rig_files: Vec::new(),
            rig_sel: 0,
            models: Vec::new(),
            model_sel: 0,
            lib: library::Library::default(),
            query: library::Query::default(),
            rows: Vec::new(),
            lib_sel: 0,
            scan_gen: 0,
            scanning: false,
            kb_open: false,
            kb_cur: 0,
            model_info: None,
            model_msg: String::new(),
            irs: Vec::new(),
            ir_a: 0,
            ir_b: 0,
            cab_view: None,
            cab_key: (-1, 0, 0, 0),
            rx,
            tx,
            gen_model: 0,
            gen_cab: 0,
            input_sel: InputSel::Auto,
            rigs_sub: crate::util::instance::save_key("amp_neural").replacen("amp_neural", "rigs", 1),
            prev_pad: [false; 16],
            ticks: 0,
            pitch: None,
            cents: 0.0,
            tuner_buf: Vec::with_capacity(tuner::NEEDED),
            status: String::new(),
            status_age: 0,
            hits: Vec::new(),
            drag: None,
            down: false,
            auto_model_tried: false,
            sd,
            slide: Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC)),
            slide_sc: 0,
        };
        a.rescan_files();
        // The bundled models are on hand at once; the card is scanned on a background thread (not in unit tests,
        // which point `sd` somewhere of their own afterwards).
        let factory = library::scan(&library::sources(&a.sd, &bundled()).into_iter().filter(|s| s.factory).collect::<Vec<_>>());
        a.query = a.lib.load_state(&a.sd.join("nam"));
        a.apply_scan(factory);
        #[cfg(not(test))]
        a.start_scan();
        // The first cabinet is built here, so the rig sounds right from its first block.
        let rate = a.sh.rate.get();
        let cabi = a.factory[0].scenes[0][P_CAB] as usize;
        a.cab_key = (cabi as i32, 0, 0, rate as i32);
        if let Ok(c) = build_cab(cabi, None, None, rate) {
            a.cab_view = Some(CabView { name_a: c.name_a.clone(), name_b: c.name_b.clone(), curve_a: c.curve_a.clone(), curve_b: c.curve_b.clone(), length_a: c.length_a, length_b: c.length_b });
            a.sh.offer_cab(c);
        }
        // PORTAMAX_AMP_VIEW=cab|fx|chain|rig|tuner opens on that view (used by the screenshot tools).
        if let Ok(v) = std::env::var("PORTAMAX_AMP_VIEW") {
            if let Some((view, _)) = VIEWS.iter().find(|(_, n)| n.eq_ignore_ascii_case(&v)) {
                a.set_view(*view);
            }
        }
        // PORTAMAX_NAM_STATE=chip=amp,sort=cost,text=fender,sel=2,kb=1 scans the card now and opens the library like
        // that (used by the screenshot tools).
        if let Ok(spec) = std::env::var("PORTAMAX_NAM_STATE") {
            a.demo_state(&spec);
        }
        let first = a.factory[0].clone();
        a.apply_rig(&first);
        a.rig_sel = 0;
        a.apply_input();
        a
    }

    // ------------------------------------------------------------------------------------------ files
    /// Rigs and impulse responses: short directory listings, done on the spot.
    fn rescan_files(&mut self) {
        let amp = self.sd.join("amp");
        let bundle = bundled();
        let cur_a = self.irs.get(self.ir_a.wrapping_sub(1)).map(|p| file_name(p));
        let cur_b = self.irs.get(self.ir_b.wrapping_sub(1)).map(|p| file_name(p));
        self.irs = scan(&[amp.join("irs"), self.sd.join("irs"), self.sd.join("nam").join("ir"), bundle.join("irs")], &["wav"]);
        self.rig_files = scan(&[amp.join(&self.rigs_sub)], &["json"]);
        let find = |list: &[PathBuf], name: &Option<String>| name.as_ref().and_then(|n| list.iter().position(|p| &file_name(p) == n)).map(|i| i + 1).unwrap_or(0);
        self.ir_a = find(&self.irs, &cur_a);
        self.ir_b = find(&self.irs, &cur_b);
    }

    /// Everything on the card: rigs and IRs now, the captures on a background thread (the answer arrives as a
    /// `Msg::Scan`). The first scan also writes `nam/README.txt`.
    fn rescan(&mut self) {
        self.rescan_files();
        let q = self.lib.load_state(&self.sd.join("nam"));
        if self.scan_gen == 0 {
            self.query = q;
        }
        self.start_scan();
    }

    fn start_scan(&mut self) {
        if std::env::var_os("PORTAMAX_NAM_STATE").is_some() {
            return; // a screenshot run has already scanned (see `demo_state`)
        }
        self.scan_gen += 1;
        self.scanning = true;
        let (tx, gen, sd) = (self.tx.clone(), self.scan_gen, self.sd.clone());
        std::thread::spawn(move || {
            library::ensure_layout(&sd.join("nam"));
            let r = library::scan(&library::sources(&sd, &bundled()));
            let _ = tx.send(Msg::Scan { gen, r });
        });
    }

    /// New scan results: the capture list, the rows on show and the selection follow, by id.
    fn apply_scan(&mut self, r: library::Scan) {
        let cur_model = self.model_entry(self.model_sel).map(|e| e.id.clone());
        // The highlighted row stays on the same capture if the player has moved off the top; at the top it stays there.
        let cur_row = if self.lib_sel == 0 { None } else { self.rows.get(self.lib_sel).and_then(|i| self.lib.entries.get(*i)).map(|e| e.id.clone()) };
        self.lib.entries = r.entries;
        self.lib.truncated = r.truncated;
        self.models = self.lib.entries.iter().filter(|e| e.status.is_ok()).map(|e| e.path.clone()).collect();
        self.model_sel = cur_model.and_then(|id| self.models.iter().position(|p| self.lib.find(&id).map(|i| &self.lib.entries[i].path == p).unwrap_or(false))).map(|i| i + 1).unwrap_or(0);
        self.refresh_rows();
        if let Some(id) = cur_row {
            if let Some(k) = self.rows.iter().position(|i| self.lib.entries[*i].id == id) {
                self.lib_sel = k;
            }
        }
    }

    /// The library entry behind a 1-based model selection.
    fn model_entry(&self, sel: usize) -> Option<&library::Entry> {
        let p = self.models.get(sel.wrapping_sub(1))?;
        self.lib.entries.iter().find(|e| &e.path == p)
    }

    /// How a rig names the model: the file name for a bundled one (it moves with the app), else the path on the card.
    fn stored_model_name(&self) -> String {
        match self.model_entry(self.model_sel) {
            Some(e) if e.factory || e.id.chars().count() > 120 => e.file.clone(),
            Some(e) => e.id.clone(),
            None => self.models.get(self.model_sel.wrapping_sub(1)).map(|p| file_name(p)).unwrap_or_default(),
        }
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    fn rig_count(&self) -> usize {
        self.factory.len() + self.rig_files.len()
    }

    pub fn rig_label(&self, i: usize) -> String {
        if i < self.factory.len() {
            self.factory[i].name.clone()
        } else {
            self.rig_files.get(i - self.factory.len()).map(|p| stem(p)).unwrap_or_default()
        }
    }

    fn load_rig_index(&mut self, i: usize) {
        let r = if i < self.factory.len() {
            Ok(self.factory[i].clone())
        } else {
            match self.rig_files.get(i - self.factory.len()) {
                Some(p) => Rig::load(p),
                None => return,
            }
        };
        match r {
            Ok(mut r) => {
                if i >= self.factory.len() {
                    r.name = self.rig_label(i);
                }
                self.rig_sel = i;
                self.apply_rig(&r);
                let n = r.name.clone();
                self.say(format!("Loaded rig {n}"));
            }
            Err(e) => self.say(format!("Rig: {e}")),
        }
    }

    fn apply_rig(&mut self, r: &Rig) {
        self.scenes = r.scenes;
        for (k, v) in r.globals.iter().enumerate() {
            self.sh.t.set(SCENE_PARAMS + k, *v);
        }
        self.rig_name = r.name.clone();
        self.scene = r.scene.min(2);
        for (i, v) in self.scenes[self.scene].iter().enumerate() {
            self.sh.t.set(i, *v);
        }
        if !r.ir_a.is_empty() || !r.ir_b.is_empty() {
            self.ir_a = self.irs.iter().position(|p| file_name(p) == r.ir_a).map(|i| i + 1).unwrap_or(0);
            self.ir_b = self.irs.iter().position(|p| file_name(p) == r.ir_b).map(|i| i + 1).unwrap_or(0);
        }
        if !r.model.is_empty() {
            let found = self.lib.find_stored(&r.model);
            match found.and_then(|k| self.models.iter().position(|p| *p == self.lib.entries[k].path)) {
                Some(i) if i + 1 != self.model_sel => self.load_model(i + 1),
                Some(_) => {}
                None => match found {
                    Some(k) => self.model_msg = format!("Model {} cannot be used: {}", r.model, self.lib.entries[k].status.reason()),
                    None => self.model_msg = format!("Model {} is not on the card", r.model),
                },
            }
        }
    }

    fn capture_rig(&mut self) -> Rig {
        self.sync_scene();
        let mut r = Rig::new(&self.rig_name);
        r.scenes = self.scenes;
        r.scene = self.scene;
        for k in 0..NP - SCENE_PARAMS {
            r.globals[k] = self.sh.t.get(SCENE_PARAMS + k);
        }
        r.model = self.stored_model_name();
        r.ir_a = self.irs.get(self.ir_a.wrapping_sub(1)).map(|p| file_name(p)).unwrap_or_default();
        r.ir_b = self.irs.get(self.ir_b.wrapping_sub(1)).map(|p| file_name(p)).unwrap_or_default();
        r
    }

    fn save_rig(&mut self) {
        let mut r = self.capture_rig();
        if self.rig_sel < self.factory.len() || r.name.is_empty() {
            let n = self.rig_files.len() + 1;
            r.name = format!("My Rig {n}");
        }
        match r.save(&self.sd.join("amp").join(&self.rigs_sub)) {
            Ok(p) => {
                self.rig_name = r.name.clone();
                self.rescan();
                self.rig_sel = self.factory.len() + self.rig_files.iter().position(|q| q.file_name() == p.file_name()).unwrap_or(0);
                self.say(format!("Saved {}", file_name(&p)));
            }
            Err(e) => self.say(format!("Save failed: {e}")),
        }
    }

    // ------------------------------------------------------------------------------------------ scenes
    fn sync_scene(&mut self) {
        for i in 0..SCENE_PARAMS {
            self.scenes[self.scene][i] = self.sh.t.get(i);
        }
    }

    fn switch_scene(&mut self, s: usize) {
        let s = s.min(2);
        if s == self.scene {
            return;
        }
        self.sync_scene();
        self.scene = s;
        for (i, v) in self.scenes[s].iter().enumerate() {
            self.sh.t.set(i, *v);
        }
    }

    // ------------------------------------------------------------------------------------------ input
    fn input_options(&self) -> Vec<InputSel> {
        let mut v = vec![InputSel::Auto, InputSel::Test];
        v.extend((0..self.bus.len()).filter(|i| *i != self.own).map(InputSel::Bus));
        v
    }

    fn apply_input(&mut self) {
        let src = match self.input_sel {
            InputSel::Auto => {
                let h = hardware_input(&self.bus);
                if h == NO_SOURCE || h == self.own { NO_SOURCE } else { h }
            }
            InputSel::Test => TEST_INPUT,
            InputSel::Bus(s) => s,
        };
        if self.sh.input.load(Ordering::Relaxed) != src {
            self.sh.input.store(src, Ordering::Relaxed);
        }
    }

    pub fn input_label(&self) -> String {
        match self.input_sel {
            InputSel::Auto => {
                let h = hardware_input(&self.bus);
                if h == NO_SOURCE || h == self.own { "Auto: no input".into() } else { "Auto: audio in".into() }
            }
            InputSel::Test => "Test guitar".into(),
            InputSel::Bus(s) => self.bus.source_name(s),
        }
    }

    fn step_input(&mut self, d: i32) {
        let opts = self.input_options();
        let at = opts.iter().position(|o| *o == self.input_sel).unwrap_or(0) as i32;
        self.input_sel = opts[(at + d.signum()).rem_euclid(opts.len() as i32) as usize];
        self.apply_input();
    }

    // ------------------------------------------------------------------------------------------ models and IRs
    fn load_model(&mut self, sel: usize) {
        let sel = sel.min(self.models.len());
        // A capture that would not fit the real-time budget is refused here, before anything changes.
        if let Some(why) = self.model_entry(sel).and_then(|e| e.refusal()) {
            self.model_msg = format!("Model: {why}");
            self.say(why);
            return;
        }
        self.model_sel = sel;
        self.gen_model += 1;
        if self.model_sel == 0 {
            self.sh.pending_share.set(0.0);
            self.sh.unload.store(true, Ordering::Release);
            if let Ok(mut g) = self.sh.pending_model.lock() {
                *g = None;
            }
            self.sh.model_waiting.store(true, Ordering::Release);
            self.model_info = None;
            self.model_msg.clear();
            return;
        }
        let path = self.models[self.model_sel - 1].clone();
        if let Some((id, note)) = self.model_entry(sel).map(|e| (e.id.clone(), e.budget_note())) {
            if !note.is_empty() {
                self.say(note);
            }
            self.lib.touch_recent(&id);
            self.save_library_state();
            self.refresh_rows();
        }
        let (tx, gen) = (self.tx.clone(), self.gen_model);
        self.model_msg = "Loading...".into();
        std::thread::spawn(move || {
            let r = neural::load_file(&path);
            let _ = tx.send(Msg::Model { gen, r });
        });
    }

    fn want_cab(&mut self) {
        let rate = self.sh.rate.get();
        let key = (self.sh.t.get(P_CAB), self.ir_a, self.ir_b, rate as i32);
        if key == self.cab_key {
            return;
        }
        self.cab_key = key;
        self.gen_cab += 1;
        let (tx, gen) = (self.tx.clone(), self.gen_cab);
        let (cabi, pa, pb) = (key.0 as usize, self.irs.get(self.ir_a.wrapping_sub(1)).cloned(), self.irs.get(self.ir_b.wrapping_sub(1)).cloned());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Cab { gen, r: build_cab(cabi, pa.as_deref(), pb.as_deref(), rate) });
        });
    }

    fn poll_messages(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Scan { gen, r } => {
                    if gen == self.scan_gen {
                        self.scanning = false;
                        self.apply_scan(r);
                    }
                }
                Msg::Model { gen, r } => {
                    if gen != self.gen_model {
                        continue;
                    }
                    match r {
                        Ok(m) => {
                            self.model_info = Some(m.info.clone());
                            self.model_msg.clear();
                            self.sh.offer_model(m);
                        }
                        Err(e) => {
                            self.model_info = None;
                            self.model_msg = format!("Model: {e}");
                        }
                    }
                }
                Msg::Cab { gen, r } => {
                    if gen != self.gen_cab {
                        continue;
                    }
                    match r {
                        Ok(c) => {
                            self.cab_view = Some(CabView { name_a: c.name_a.clone(), name_b: c.name_b.clone(), curve_a: c.curve_a.clone(), curve_b: c.curve_b.clone(), length_a: c.length_a, length_b: c.length_b });
                            self.sh.offer_cab(c);
                        }
                        Err(e) => {
                            self.cab_key = (-1, 0, 0, 0);
                            self.say(format!("IR: {e}"));
                            // Fall back to the built-in cabinet so the rig keeps sounding.
                            self.ir_a = 0;
                            self.ir_b = 0;
                        }
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------------------------------ controls
    pub fn ctl_label(&self, c: Ctl) -> String {
        match c {
            Ctl::P(i) => DEFS[i].label.to_string(),
            Ctl::Input => "Input".into(),
            Ctl::Scene => "Scene".into(),
            Ctl::Rig => "Rig".into(),
            Ctl::Model => "Neural Model".into(),
            Ctl::IrA => "IR A".into(),
            Ctl::IrB => "IR B".into(),
        }
    }

    fn pick_name(list: &[PathBuf], sel: usize, none: &str) -> String {
        if sel == 0 { none.to_string() } else { list.get(sel - 1).map(|p| stem(p)).unwrap_or_else(|| none.to_string()) }
    }

    pub fn ctl_text(&self, c: Ctl) -> String {
        match c {
            Ctl::P(i) => show(i, self.sh.t.get(i)),
            Ctl::Input => self.input_label(),
            Ctl::Scene => ["A", "B", "C"][self.scene].to_string(),
            Ctl::Rig => self.rig_label(self.rig_sel),
            Ctl::Model => Self::pick_name(&self.models, self.model_sel, "(none)"),
            Ctl::IrA => Self::pick_name(&self.irs, self.ir_a, "Built-in"),
            Ctl::IrB => Self::pick_name(&self.irs, self.ir_b, "Same as A"),
        }
    }

    pub fn ctl_norm(&self, c: Ctl) -> f32 {
        match c {
            Ctl::P(i) => self.sh.t.norm(i),
            Ctl::Scene => self.scene as f32 / 2.0,
            _ => 0.0,
        }
    }

    pub fn ctl_shape(&self, c: Ctl) -> RowShape {
        let t = &self.sh.t;
        match c {
            Ctl::P(i) => match i {
                P_BOOST_ON | P_AMP | P_EQPOS | P_OS | P_LEVEL_MATCH | P_CAB_ON | P_CAB | P_DLY_ON | P_REV_ON | P_TUNER | P_TUNER_MUTE | P_BYPASS => t.choice(i),
                _ => t.slider(i),
            },
            Ctl::Scene => RowShape::choice(self.scene, 3),
            Ctl::Input => RowShape::choice(self.input_options().iter().position(|o| *o == self.input_sel).unwrap_or(0), self.input_options().len()),
            Ctl::Rig => RowShape::choice(self.rig_sel, self.rig_count()),
            Ctl::Model => RowShape::choice(self.model_sel, self.models.len() + 1),
            Ctl::IrA => RowShape::choice(self.ir_a, self.irs.len() + 1),
            Ctl::IrB => RowShape::choice(self.ir_b, self.irs.len() + 1),
        }
    }

    pub fn is_toggle(c: Ctl) -> bool {
        matches!(c, Ctl::P(P_BOOST_ON | P_LEVEL_MATCH | P_CAB_ON | P_DLY_ON | P_REV_ON | P_TUNER | P_TUNER_MUTE | P_BYPASS))
    }

    fn step_list(sel: usize, len: usize, d: i32) -> usize {
        (sel as i32 + d.signum()).rem_euclid(len as i32 + 1) as usize
    }

    fn adjust(&mut self, c: Ctl, d: i32) {
        if d == 0 {
            return;
        }
        match c {
            Ctl::P(i) => {
                let def = self.sh.t.def(i);
                let reps = if def.max - def.min >= 50 && def.step == 1 && !def.wrap { d.unsigned_abs().min(6) * 2 } else { d.unsigned_abs().min(6) };
                for _ in 0..reps {
                    self.sh.t.nudge(i, d);
                }
            }
            Ctl::Input => self.step_input(d),
            Ctl::Scene => self.switch_scene((self.scene as i32 + d.signum()).rem_euclid(3) as usize),
            Ctl::Rig => {
                let n = self.rig_count();
                if n > 0 {
                    let i = (self.rig_sel as i32 + d.signum()).rem_euclid(n as i32) as usize;
                    self.load_rig_index(i);
                }
            }
            Ctl::Model => {
                let s = Self::step_list(self.model_sel, self.models.len(), d);
                self.load_model(s);
            }
            Ctl::IrA => self.ir_a = Self::step_list(self.ir_a, self.irs.len(), d),
            Ctl::IrB => self.ir_b = Self::step_list(self.ir_b, self.irs.len(), d),
        }
    }

    fn reset(&mut self, c: Ctl) {
        match c {
            Ctl::P(i) => self.sh.t.reset(i),
            Ctl::Rig => self.save_rig(),
            Ctl::IrA => self.ir_a = 0,
            Ctl::IrB => self.ir_b = 0,
            _ => {}
        }
    }

    fn flip(&mut self, i: usize) {
        let v = self.sh.t.get(i);
        self.sh.t.set(i, if v == 0 { 1 } else { 0 });
    }

    pub fn set_view(&mut self, v: View) {
        if v == self.view {
            return;
        }
        if v == View::Tuner {
            self.sh.t.set(P_TUNER, 1);
            self.pitch = None;
        } else if self.view == View::Tuner {
            self.sh.t.set(P_TUNER, 0);
        }
        if v == View::Rig {
            self.rescan();
        }
        self.view = v;
        self.focus = 0;
    }

    fn focused(&self) -> Ctl {
        let c = controls(self.view);
        c[self.focus.min(c.len() - 1)]
    }

    fn pads(&mut self, input: &Input) {
        for p in 0..16 {
            let edge = input.grid[p] && !self.prev_pad[p];
            self.prev_pad[p] = input.grid[p];
            if !edge {
                continue;
            }
            match p {
                0..=2 => self.switch_scene(p),
                3 => self.flip(P_BYPASS),
                4 => self.set_view(View::Amp),
                5 => self.set_view(View::Cab),
                6 => self.set_view(View::Fx),
                7 => self.set_view(View::Chain),
                8 => self.flip(P_BOOST_ON),
                9 => {
                    let g = self.sh.t.get(P_GATE);
                    self.sh.t.set(P_GATE, if g <= -90 { DEFS[P_GATE].default } else { -90 });
                }
                10 => self.flip(P_DLY_ON),
                11 => self.flip(P_REV_ON),
                12 | 13 => {
                    let n = self.rig_count() as i32;
                    if n > 0 {
                        let i = (self.rig_sel as i32 + if p == 13 { 1 } else { -1 }).rem_euclid(n) as usize;
                        self.load_rig_index(i);
                    }
                }
                14 if self.view == View::Library => self.lib_cycle_sort(),
                14 => self.set_view(if self.view == View::Tuner { View::Amp } else { View::Tuner }),
                15 if self.view == View::Library => self.kb_open = true,
                _ => self.flip(P_CAB_ON),
            }
        }
    }

    fn update_tuner(&mut self) {
        if self.view != View::Tuner {
            return;
        }
        let sr = self.sh.rate.get();
        self.sh.tuner_window(&mut self.tuner_buf, tuner::NEEDED);
        let reference = self.sh.t.get(P_REF) as f32;
        let p = tuner::detect(&self.tuner_buf, sr, reference);
        match (&p, &self.pitch) {
            (Some(n), Some(o)) if n.note == o.note => self.cents += (n.cents - self.cents) * 0.4,
            (Some(n), _) => self.cents = n.cents,
            _ => {}
        }
        if p.is_some() {
            self.pitch = p;
        } else if self.sh.in_level.get() < 0.01 {
            self.pitch = None;
        }
    }

    fn common_tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        self.poll_messages();
        self.sh.empty_retired();
        if self.ticks % 20 == 0 {
            self.apply_input();
        }
        // Gate inputs for the scenes.
        for s in 0..3 {
            if self.scene_jacks[s].poll() {
                self.switch_scene(s);
            }
        }
        if !self.auto_model_tried && self.sh.t.get(P_AMP) == 4 && self.model_sel == 0 && !self.models.is_empty() {
            self.auto_model_tried = true;
            let first = self.models.iter().position(|p| file_name(p).starts_with("ref_")).unwrap_or(0) + 1;
            self.load_model(first);
        }
        self.want_cab();
        if self.status_age < 400 {
            self.status_age += 1;
        } else {
            self.status.clear();
        }
    }

    // ------------------------------------------------------------------------------------------ touch
    fn pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.down = false;
            self.drag = None;
            return;
        }
        if self.down {
            if let Some((Ctl::P(i), y0, n0)) = self.drag {
                self.sh.t.set_norm(i, crate::touch_range::knob(n0, y0 - y));
            }
            return;
        }
        self.down = true;
        let Some(h) = self.hits.iter().find(|h| x >= h.x && x < h.x + h.w && y >= h.y && y < h.y + h.h).cloned() else { return };
        if let Some(k) = controls(self.view).iter().position(|c| *c == h.ctl) {
            self.focus = k;
        }
        match h.kind {
            ui::HitKind::Knob => self.drag = Some((h.ctl, y, self.ctl_norm(h.ctl))),
            ui::HitKind::Toggle => {
                if let Ctl::P(i) = h.ctl {
                    self.flip(i);
                }
            }
            ui::HitKind::Step => self.adjust(h.ctl, if x < h.x + h.w * 0.35 { -1 } else { 1 }),
            ui::HitKind::Scene(s) => self.switch_scene(s),
            ui::HitKind::View(v) => self.set_view(v),
            ui::HitKind::Save => self.save_rig(),
            ui::HitKind::RigRow(i) => self.load_rig_index(i),
            ui::HitKind::ModelRow(i) => self.load_model(i),
            ui::HitKind::LibRow(k) => {
                if self.lib_sel == k {
                    self.lib_load_selected();
                } else {
                    self.lib_sel = k.min(self.rows.len().saturating_sub(1));
                }
            }
            ui::HitKind::LibFav(k) => {
                self.lib_sel = k.min(self.rows.len().saturating_sub(1));
                self.lib_toggle_fav();
            }
            ui::HitKind::LibChip(c) => self.lib_set_chip(c),
            ui::HitKind::LibSort => self.lib_cycle_sort(),
            ui::HitKind::LibSearch => self.kb_open = true,
            ui::HitKind::LibPage(d) => self.lib_page(d),
            ui::HitKind::LibLoad => self.lib_load_selected(),
            ui::HitKind::LibFavSel => self.lib_toggle_fav(),
            ui::HitKind::LibKey(k) => self.lib_key(k),
        }
    }

    // ------------------------------------------------------------------------------------------ library
    const ROWS_PER_PAGE: usize = 5;

    fn save_library_state(&self) {
        self.lib.save_state(&self.sd.join("nam"), &self.query);
    }

    fn refresh_rows(&mut self) {
        self.rows = self.lib.view(&self.query);
        self.lib_sel = self.lib_sel.min(self.rows.len().saturating_sub(1));
    }

    fn lib_entry(&self, k: usize) -> Option<&library::Entry> {
        self.rows.get(k).and_then(|i| self.lib.entries.get(*i))
    }

    fn lib_move(&mut self, d: i32) {
        if !self.rows.is_empty() {
            self.lib_sel = (self.lib_sel as i32 + d).clamp(0, self.rows.len() as i32 - 1) as usize;
        }
    }

    fn lib_page(&mut self, d: i32) {
        if self.rows.is_empty() {
            return;
        }
        let top = self.lib_sel / Self::ROWS_PER_PAGE * Self::ROWS_PER_PAGE;
        let to = (top as i32 + d.signum() * Self::ROWS_PER_PAGE as i32).clamp(0, self.rows.len() as i32 - 1) as usize;
        self.lib_sel = to;
    }

    fn lib_set_chip(&mut self, c: library::Chip) {
        self.query.chip = c;
        self.lib_sel = 0;
        self.refresh_rows();
        self.save_library_state();
    }

    fn lib_cycle_sort(&mut self) {
        self.query.sort = self.query.sort.step(1);
        self.refresh_rows();
        self.save_library_state();
    }

    fn lib_toggle_fav(&mut self) {
        let Some(id) = self.lib_entry(self.lib_sel).map(|e| e.id.clone()) else { return };
        let on = self.lib.toggle_fav(&id);
        self.save_library_state();
        self.refresh_rows();
        if let Some(k) = self.rows.iter().position(|i| self.lib.entries[*i].id == id) {
            self.lib_sel = k;
        }
        self.say(if on { "Added to favourites" } else { "Removed from favourites" });
    }

    /// Load the highlighted capture; a file that cannot be used says why instead.
    fn lib_load_selected(&mut self) {
        let Some(e) = self.lib_entry(self.lib_sel) else { return };
        if let Some(why) = e.refusal() {
            self.say(why.clone());
            self.model_msg = format!("Model: {why}");
            return;
        }
        let path = e.path.clone();
        if let Some(i) = self.models.iter().position(|p| *p == path) {
            self.load_model(i + 1);
        }
        if self.sh.t.get(P_AMP) != 4 {
            self.sh.t.set(P_AMP, 4);
        }
    }

    const KEYS: [&'static str; 40] = [
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "SPACE", "DEL", "CLEAR", "OK",
    ];

    fn lib_key(&mut self, k: usize) {
        self.kb_cur = k.min(Self::KEYS.len() - 1);
        match Self::KEYS[self.kb_cur] {
            "OK" => self.kb_open = false,
            "CLEAR" => self.query.text.clear(),
            "DEL" => {
                self.query.text.pop();
            }
            "SPACE" => {
                if !self.query.text.is_empty() && !self.query.text.ends_with(' ') && self.query.text.len() < 40 {
                    self.query.text.push(' ');
                }
            }
            c => {
                if self.query.text.len() < 40 {
                    self.query.text.push_str(&c.to_lowercase());
                }
            }
        }
        self.lib_sel = 0;
        self.refresh_rows();
    }

    fn library_input(&mut self, input: &Input) {
        if self.kb_open {
            let d = input.navigation_steps.signum() + input.knob1.signum() + input.knob2.signum();
            if d != 0 {
                self.kb_cur = (self.kb_cur as i32 + d.signum()).rem_euclid(Self::KEYS.len() as i32) as usize;
            }
            if input.knob2_press || input.stick_click {
                self.lib_key(self.kb_cur);
            }
        } else {
            let d = input.navigation_steps.signum() + input.knob1.signum();
            if d != 0 {
                self.lib_move(d.signum());
            }
            if input.knob2 != 0 {
                self.lib_set_chip(self.query.chip.step(input.knob2));
            }
            if input.knob2_press {
                self.lib_load_selected();
            }
            if input.stick_click {
                self.lib_toggle_fav();
            }
        }
        if input.knob1_press {
            let at = VIEWS.iter().position(|v| v.0 == self.view).unwrap_or(0);
            self.set_view(VIEWS[(at + 1) % VIEWS.len()].0);
        }
    }

    /// `chip=amp,sort=cost,text=fender,sel=2,kb=1`: scan the card now and open the library like that.
    fn demo_state(&mut self, spec: &str) {
        let r = library::scan(&library::sources(&self.sd, &bundled()));
        self.apply_scan(r);
        // this scan is the answer: a background scan started by on_enter would only repeat it
        self.scan_gen += 1;
        self.scanning = false;
        for kv in spec.split(',') {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            match k.trim() {
                "chip" => self.query.chip = library::Chip::ORDER.iter().copied().find(|c| c.label().eq_ignore_ascii_case(v)).unwrap_or(library::Chip::All),
                "sort" => self.query.sort = library::Sort::ORDER.iter().copied().find(|c| c.label().eq_ignore_ascii_case(v)).unwrap_or(library::Sort::Name),
                "text" => self.query.text = v.replace('+', " "),
                "kb" => self.kb_open = v == "1",
                "fav" => {
                    for id in v.split('+').filter(|s| !s.is_empty()) {
                        if let Some(i) = self.lib.entries.iter().position(|e| e.file.to_lowercase().contains(&id.to_lowercase())) {
                            let id = self.lib.entries[i].id.clone();
                            if !self.lib.is_fav(&id) {
                                self.lib.favs.push(id);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.refresh_rows();
        if let Some(n) = spec.split(',').find_map(|kv| kv.strip_prefix("sel=")).and_then(|v| v.parse::<usize>().ok()) {
            self.lib_sel = n.min(self.rows.len().saturating_sub(1));
        }
    }

    // ------------------------------------------------------------------------------------------ menu rows
    fn menu_ctl(row: usize) -> Ctl {
        match row {
            0 => Ctl::Input,
            1 => Ctl::Scene,
            2 => Ctl::Rig,
            3 => Ctl::Model,
            4 => Ctl::IrA,
            5 => Ctl::IrB,
            r => Ctl::P((r - 6).min(NP - 1)),
        }
    }

    fn menu_rows() -> usize {
        6 + NP
    }
}

/// The slide's view of the amp: its controls are the menu rows (`slint_rows`), so a slide value is the row's value.
struct SlideHost<'a>(&'a mut AmpApp);

impl SlideHost<'_> {
    /// How many choices a stepped row has (0: continuous).
    fn count(&self, c: Ctl) -> usize {
        let a = &*self.0;
        match c {
            Ctl::P(i) if AmpApp::is_toggle(c) || matches!(i, P_AMP | P_EQPOS | P_OS | P_CAB) => {
                let d = a.sh.t.def(i);
                ((d.max - d.min) / d.step.max(1) + 1) as usize
            }
            Ctl::P(_) => 0,
            Ctl::Input => a.input_options().len(),
            Ctl::Scene => 3,
            Ctl::Rig => a.rig_count(),
            Ctl::Model => a.models.len() + 1,
            Ctl::IrA | Ctl::IrB => a.irs.len() + 1,
        }
    }
    /// A stepped row's choice now.
    fn at(&self, c: Ctl) -> usize {
        let a = &*self.0;
        match c {
            Ctl::P(i) => {
                let d = a.sh.t.def(i);
                ((a.sh.t.get(i) - d.min) / d.step.max(1)).max(0) as usize
            }
            Ctl::Input => a.input_options().iter().position(|o| *o == a.input_sel).unwrap_or(0),
            Ctl::Scene => a.scene,
            Ctl::Rig => a.rig_sel,
            Ctl::Model => a.model_sel,
            Ctl::IrA => a.ir_a,
            Ctl::IrB => a.ir_b,
        }
    }
    /// Puts a stepped row on choice `k` (only when it changes: rigs and models load).
    fn choose(&mut self, c: Ctl, k: usize) {
        if k == self.at(c) {
            return;
        }
        let a = &mut *self.0;
        match c {
            Ctl::P(i) => {
                let d = a.sh.t.def(i);
                a.sh.t.set(i, d.min + k as i32 * d.step.max(1));
            }
            Ctl::Input => {
                if let Some(o) = a.input_options().get(k).copied() {
                    a.input_sel = o;
                    a.apply_input();
                }
            }
            Ctl::Scene => a.switch_scene(k.min(2)),
            Ctl::Rig => a.load_rig_index(k),
            Ctl::Model => a.load_model(k),
            Ctl::IrA => a.ir_a = k,
            Ctl::IrB => a.ir_b = k,
        }
    }
}

impl crate::app::play_kit::PlayHost for SlideHost<'_> {
    fn kit_control_count(&self) -> usize {
        AmpApp::menu_rows()
    }
    fn kit_label(&self, i: usize) -> String {
        self.0.ctl_label(AmpApp::menu_ctl(i))
    }
    fn kit_value(&self, i: usize) -> String {
        self.0.ctl_text(AmpApp::menu_ctl(i))
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        let c = AmpApp::menu_ctl(i);
        let n = self.count(c);
        if n == 0 {
            Some(self.0.ctl_norm(c))
        } else {
            Some(if n < 2 { 0.0 } else { self.at(c).min(n - 1) as f32 / (n - 1) as f32 })
        }
    }
    fn kit_stepped(&self, i: usize) -> bool {
        self.count(AmpApp::menu_ctl(i)) > 0
    }
    fn kit_steps(&self, i: usize) -> usize {
        self.count(AmpApp::menu_ctl(i))
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.0.adjust(AmpApp::menu_ctl(i), delta);
    }
    fn kit_reset(&mut self, i: usize) {
        self.0.reset(AmpApp::menu_ctl(i));
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let c = AmpApp::menu_ctl(i);
        let n = self.count(c);
        match c {
            Ctl::P(p) if n == 0 => self.0.sh.t.set_norm(p, v.clamp(0.0, 1.0)),
            _ if n > 0 => self.choose(c, (v.clamp(0.0, 1.0) * (n - 1) as f32).round() as usize),
            _ => {}
        }
    }
}

impl AmpApp {
    /// What the slide's pictures read besides the controls: the rig's name (status), the meters and lamps, the cab's
    /// two mic responses (lanes), the rigs ("R:"), the captures with their cost ("M:"), the model card ("I:") and the
    /// tuner's note ("N:").
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let sh = &self.sh;
        let lvl = |x: f32| ((20.0 * x.max(1e-4).log10() + 60.0) / 60.0).clamp(0.0, 1.0);
        let amp = sh.t.get(P_AMP).clamp(0, 4);
        let lat = ((if sh.t.get(P_CAB_ON) == 1 { 128.0 } else { 0.0 }) + if amp < 4 { [0.0, 30.0, 45.0][sh.t.get(P_OS).clamp(0, 2) as usize] } else { 0.0 }) / sh.rate.get().max(1.0) * 1000.0;
        let mut meters: Vec<(String, f32)> = vec![
            ("IN".into(), lvl(sh.in_level.get())),
            ("OUT".into(), lvl(sh.out_level.get())),
            ("CLIP".into(), sh.clip.get()),
            ("GATE".into(), sh.gate_gain.get()),
            ("CPU".into(), sh.cpu.get()),
            ("LAT".into(), lat),
            ("T60".into(), reverb_t60(sh.t.get(P_REV_DECAY))),
            ("RSEL".into(), self.rig_sel as f32),
            ("MSEL".into(), self.model_sel as f32),
            ("PITCH".into(), self.pitch.is_some() as u8 as f32),
            ("CENTS".into(), self.cents),
            ("HZ".into(), self.pitch.map(|p| p.hz).unwrap_or(0.0)),
        ];
        if let Some(p) = self.pitch {
            meters.push((format!("N:{}", crate::util::note_name(p.note)), 0.0));
        }
        for i in 0..self.rig_count() {
            meters.push((format!("R:{}", self.rig_label(i)), 0.0));
        }
        meters.push(("M:(none)".into(), -1.0));
        for k in 1..=self.models.len() {
            let cost = self.model_entry(k).map(|e| e.cost()).unwrap_or(-1.0);
            meters.push((format!("M:{}", stem(&self.models[k - 1])), cost));
        }
        let card: Vec<String> = match (&self.model_info, amp == 4) {
            (Some(i), true) => vec![i.name.clone(), format!("{} \u{b7} {} weights", i.arch, i.weights), format!("load {:.0}%", sh.model_cpu.get() * 100.0)],
            (None, true) => vec!["No model: dry DI".into(), "captures go in nam/ on the card".into()],
            _ => vec!["Built-in physical model".into(), format!("{} {} OS", AMP_CHOICES[amp as usize], OS_NAMES[sh.t.get(P_OS).clamp(0, 2) as usize])],
        };
        meters.extend(card.into_iter().map(|s| (format!("I:{s}"), 0.0)));
        let lanes = match &self.cab_view {
            Some(v) => vec![v.curve_a.clone(), v.curve_b.clone()],
            None => Vec::new(),
        };
        crate::ui_kit::slide_kit::Live { meters, lanes, status: self.rig_name.clone(), ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut SlideHost(self))
    }

    /// The view a slide screen is (HOME is the amp).
    fn view_of_screen(sc: usize) -> View {
        if sc == 0 { View::Amp } else { VIEWS.get(sc - 1).map(|v| v.0).unwrap_or(View::Amp) }
    }

    /// One frame with the slide up: the pads, the scenes' gates, the tuner as ever; the knobs, the shoulders and the
    /// D-pad are the slide's. The app's view follows the screen (the tuner listens on TUNER), and a pad that picks a
    /// view turns the slide to it.
    fn tick_slide(&mut self, input: &Input) {
        self.common_tick();
        let before = self.view;
        self.pads(input);
        if let Some(mut s) = self.slide.take() {
            if self.view != before {
                if let Some(k) = VIEWS.iter().position(|v| v.0 == self.view) {
                    s.goto(k + 1);
                }
            }
            s.tick(&mut SlideHost(self), input);
            let sc = s.screen();
            if sc != self.slide_sc {
                self.slide_sc = sc;
                self.set_view(Self::view_of_screen(sc));
            }
            self.slide = Some(s);
        }
        self.update_tuner();
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> AmpApp {
    let mut a = AmpApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    a.sd = std::env::temp_dir().join(format!("rove-amp-slide-sd-{}", std::process::id()));
    a
}

impl App for AmpApp {
    fn play_surface(&self) -> bool {
        true
    }
    crate::slide_app_hooks!();
    fn needs_background_audio(&self) -> bool {
        true
    }
    /// What audio input `port` listens to now (`None`: no such port; `Some(None)`: nothing).
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| if let InputSel::Bus(s) = self.input_sel { Some(s) } else { None })
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 {
            return false;
        }
        self.input_sel = match source {
            Some(s) if s != self.own => InputSel::Bus(s),
            _ => InputSel::Auto,
        };
        self.apply_input();
        true
    }
    fn on_enter(&mut self) {
        self.rescan();
    }
    fn hint(&self) -> String {
        if self.view == View::Library && !self.menu {
            if self.kb_open {
                "\u{2191}\u{2193}\u{25C0}\u{25B6} KEY \u{B7} D-PAD TYPE \u{B7} OK CLOSES".into()
            } else {
                "\u{2191}\u{2193} PICK \u{B7} \u{25C0}\u{25B6} FILTER \u{B7} L1+SELECT LOAD \u{B7} PAD 15 SORT \u{B7} PAD 16 SEARCH".into()
            }
        } else if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} R1 AMP VIEW".into()
        } else {
            "PADS SCENES \u{B7} \u{2191}\u{2193} CONTROL \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} R1 MENU".into()
        }
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        (0..Self::menu_rows()).map(|r| {
            let c = Self::menu_ctl(r);
            (self.ctl_label(c), self.ctl_text(c), false)
        }).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        (0..Self::menu_rows()).map(|r| self.ctl_shape(Self::menu_ctl(r))).collect()
    }
    fn slint_selected(&self) -> usize {
        self.row
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if index < Self::menu_rows() {
            self.adjust(Self::menu_ctl(index), delta);
        }
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.menu {
            return SlintExtra::None;
        }
        let (cells, hits) = ui::frame(self);
        self.hits = hits;
        SlintExtra::Daw(DawExtra { cells, w: 784.0, h: 360.0 })
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pick(x, y);
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        self.sh.t.params(&[], |i| show(i, self.sh.t.get(i)))
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        self.sh.t.restore(saved);
        for i in 0..SCENE_PARAMS {
            self.scenes[self.scene][i] = self.sh.t.get(i);
        }
    }
    fn tick(&mut self, input: &Input) {
        if self.slide.is_some() {
            self.tick_slide(input);
            return;
        }
        self.common_tick();
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        self.pads(input);
        self.update_tuner();
        if self.menu {
            if input.navigation_steps != 0 {
                self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, Self::menu_rows() as i32 - 1) as usize;
            }
            if input.knob2 != 0 {
                self.adjust(Self::menu_ctl(self.row), input.knob2.signum());
            }
            if input.knob2_press {
                self.reset(Self::menu_ctl(self.row));
            }
            return;
        }
        if self.view == View::Library {
            self.library_input(input);
            return;
        }
        let n = controls(self.view).len() as i32;
        let step = input.knob1.signum() + input.navigation_steps.signum();
        if step != 0 {
            self.focus = (self.focus as i32 + step.signum()).rem_euclid(n) as usize;
        }
        if input.knob1_press {
            let at = VIEWS.iter().position(|v| v.0 == self.view).unwrap_or(0);
            self.set_view(VIEWS[(at + 1) % VIEWS.len()].0);
        }
        let f = self.focused();
        if input.knob2 != 0 {
            self.adjust(f, input.knob2);
        }
        if input.knob2_press {
            self.reset(f);
        }
    }
    fn background_tick(&mut self) {
        self.common_tick();
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        ui::screen(self, fb);
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        // The mixer pair and the registered jacks are shared with the audio thread; the processor owns copies.
        Some(Box::new(Proc::new(Arc::clone(&self.sh), Arc::clone(&self.bus), (Arc::clone(&self.mixer_gain.0), Arc::clone(&self.mixer_gain.1)), self.cv.clone(), self.gates.clone(), Arc::clone(&self.bus_out))))
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(AmpApp::new(ctx.get(), ctx.get(), ctx.get()))
}

#[allow(dead_code)]
fn _table_is_used(_: &Table<NP>) {}
