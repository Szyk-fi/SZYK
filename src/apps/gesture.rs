//! Gesture: hand tracking from the front camera, as modulation and notes. Two hands (left and right of the
//! picture) give X, Y, depth (how near, from the hand's size), a pinch amount, how open the hand is, and each
//! finger's extension, all as CV; gates for fist, point, peace, thumbs up, pinch and flat palm; four swipe
//! triggers; and a note source ("Gesture") that plays a note while a hand pinches (pitch from its height,
//! quantised to a scale) and a chord tone on each swipe.
//!
//! The vision runs on its own thread (`camera_ai`): MediaPipe palm and hand-landmark networks under `tract`,
//! no network at run time. Every output is on the mod bus, so any dial of any app can be patched to it.
//! Calibration (the range each output covers), inversion and the note settings are saved per app. The camera
//! switch is off at every start.

use crate::app::{App, AppContext};
use crate::camera_ai::analysis::{Analysis, W_HANDS};
use crate::camera_ai::bank::{Bank, ChanSpec, Kind};
use crate::camera_ai::camapp::{AudioExtra, CamApp, CamKind, Painter};
use crate::camera_ai::gestures::Gesture;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut};
use crate::util::AtomicF32;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub const NAME: &str = "Gesture";
pub const ID: &str = "gesture";

const CV: [(&str, f32, f32, Kind); 10] = [
    ("X", 0.05, 0.95, Kind::Cv),
    ("Y", 0.05, 0.95, Kind::Cv),
    ("Depth", 0.04, 0.22, Kind::Cv),
    ("Pinch", 0.0, 1.0, Kind::Cv),
    ("Spread", 0.0, 1.0, Kind::Cv),
    ("Thumb", 0.0, 1.0, Kind::Cv),
    ("Index", 0.0, 1.0, Kind::Cv),
    ("Middle", 0.0, 1.0, Kind::Cv),
    ("Ring", 0.0, 1.0, Kind::Cv),
    ("Little", 0.0, 1.0, Kind::Cv),
];
const GATES: [(&str, Gesture); 6] = [("Fist", Gesture::Fist), ("Point", Gesture::Point), ("Peace", Gesture::Peace), ("Thumbs Up", Gesture::ThumbsUp), ("Pinching", Gesture::Pinch), ("Palm", Gesture::Open)];
const SWIPES: [&str; 4] = ["Swipe Left", "Swipe Right", "Swipe Up", "Swipe Down"];
const PER_HAND: usize = CV.len() + GATES.len();

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

pub fn specs() -> &'static [ChanSpec] {
    static S: OnceLock<Vec<ChanSpec>> = OnceLock::new();
    S.get_or_init(|| {
        let mut v = Vec::new();
        for h in ["L", "R"] {
            for (n, lo, hi, kind) in CV {
                v.push(ChanSpec { label: leak(format!("{h} {n}")), port: leak(format!("Gesture: {h} {n}")), kind, lo, hi });
            }
            for (n, _) in GATES {
                v.push(ChanSpec { label: leak(format!("{h} {n}")), port: leak(format!("Gesture: {h} {n}")), kind: Kind::Gate, lo: 0.0, hi: 1.0 });
            }
        }
        for n in SWIPES {
            v.push(ChanSpec { label: n, port: leak(format!("Gesture: {n}")), kind: Kind::Trigger, lo: 0.0, hi: 1.0 });
        }
        v.push(ChanSpec { label: "Hands", port: "Gesture: Hands", kind: Kind::Cv, lo: 0.0, hi: 2.0 });
        v
    })
}

/// The scales the note output can quantise to.
const SCALES: [(&str, &[i32]); 4] = [("Major", &[0, 2, 4, 5, 7, 9, 11]), ("Minor", &[0, 2, 3, 5, 7, 8, 10]), ("Pentatonic", &[0, 3, 5, 7, 10]), ("Chromatic", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11])];

struct NoteParams {
    on: AtomicBool,
    root: AtomicF32,
    scale: AtomicF32,
    octave: AtomicF32,
    range: AtomicF32,
}

/// The note a height (0..1, up = high) plays.
pub fn note_for(y: f32, root: i32, scale: usize, octave: i32, range: i32) -> u8 {
    let sc = SCALES[scale.min(SCALES.len() - 1)].1;
    let total = sc.len() as i32 * range.max(1);
    let deg = ((y.clamp(0.0, 0.9999)) * total as f32) as i32;
    let n = (octave + 1) * 12 + root + (deg / sc.len() as i32) * 12 + sc[(deg % sc.len() as i32) as usize];
    n.clamp(0, 127) as u8
}

pub struct GestureKind {
    params: Arc<NoteParams>,
    notes: Mutex<Option<NoteOut>>,
    route: crate::note_bus::NoteRoute,
}

impl GestureKind {
    pub fn new(notes: Option<Arc<NoteBus>>) -> GestureKind {
        let (route, out) = crate::note_bus::NoteRoute::new(notes, NAME, ID, false);
        GestureKind {
            route,
            params: Arc::new(NoteParams { on: AtomicBool::new(true), root: AtomicF32::new(0.0), scale: AtomicF32::new(2.0), octave: AtomicF32::new(3.0), range: AtomicF32::new(2.0) }),
            notes: Mutex::new(Some(out)),
        }
    }
}

const SKELETON: [(usize, usize); 21] = [(0, 1), (1, 2), (2, 3), (3, 4), (0, 5), (5, 6), (6, 7), (7, 8), (5, 9), (9, 10), (10, 11), (11, 12), (9, 13), (13, 14), (14, 15), (15, 16), (13, 17), (17, 18), (18, 19), (19, 20), (0, 17)];

impl CamKind for GestureKind {
    fn id(&self) -> &'static str {
        ID
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn mask(&self) -> u32 {
        W_HANDS
    }
    fn specs(&self) -> &'static [ChanSpec] {
        specs()
    }
    fn accent(&self) -> (u8, u8, u8) {
        (120, 220, 150)
    }

    fn extractor(&self) -> Box<dyn FnMut(&Analysis, &mut [f32]) + Send> {
        // X and Y hold where the hand was when it leaves; everything else falls to rest.
        let mut hold = [[0.5f32; 2]; 2];
        Box::new(move |a, raw| {
            for slot in 0..2 {
                let base = slot * PER_HAND;
                match a.hands.iter().find(|h| h.slot == slot) {
                    Some(h) => {
                        hold[slot] = [h.center[0], 1.0 - h.center[1]];
                        raw[base] = h.center[0];
                        raw[base + 1] = 1.0 - h.center[1];
                        raw[base + 2] = h.feat.palm_len / a.w.max(1) as f32;
                        raw[base + 3] = h.feat.pinch;
                        raw[base + 4] = h.feat.open;
                        for f in 0..5 {
                            raw[base + 5 + f] = h.feat.fingers[f];
                        }
                        for (g, (_, kind)) in GATES.iter().enumerate() {
                            raw[base + CV.len() + g] = (h.feat.gesture == *kind) as u8 as f32;
                        }
                    }
                    None => {
                        raw[base] = hold[slot][0];
                        raw[base + 1] = hold[slot][1];
                    }
                }
            }
            let sw = PER_HAND * 2;
            for (_, s) in &a.swipes {
                raw[sw + *s as usize] = 1.0;
            }
            raw[sw + 4] = a.hands.len() as f32;
        })
    }

    fn overlay(&self, a: &Analysis, p: &mut Painter) {
        let accent = p.color;
        for h in &a.hands {
            let col = if h.slot == 0 { crate::apps::kids_kit::rgb(120, 220, 150) } else { crate::apps::kids_kit::rgb(255, 190, 90) };
            for (i, j) in SKELETON {
                p.line((h.pts[i][0], h.pts[i][1]), (h.pts[j][0], h.pts[j][1]), col);
            }
            for (i, pt) in h.pts.iter().enumerate() {
                p.dot(pt[0], pt[1], if [4, 8, 12, 16, 20].contains(&i) { 3 } else { 2 }, if i == 4 || i == 8 { crate::apps::kids_kit::WHITE } else { col });
            }
            p.label(&format!("{} {}", if h.slot == 0 { "L" } else { "R" }, h.feat.gesture.name()), h.center[0] - 0.08, h.center[1] + 0.12, accent);
        }
        for (slot, s) in &a.swipes {
            p.label(&format!("{} swipe {s:?}", if *slot == 0 { "L" } else { "R" }), 0.3, 0.02, accent);
        }
    }

    fn readout(&self, a: &Analysis) -> String {
        if !a.active {
            return "no picture yet".into();
        }
        match a.hands.len() {
            0 => "no hand in view".into(),
            _ => a.hands.iter().map(|h| format!("{} {} pinch {:.0}%", if h.slot == 0 { "L" } else { "R" }, h.feat.gesture.name(), h.feat.pinch * 100.0)).collect::<Vec<_>>().join("  "),
        }
    }

    fn route(&self) -> Option<&crate::note_bus::NoteRoute> {
        Some(&self.route)
    }

    fn extras(&self) -> Vec<(&'static str, String, f32)> {
        let p = &self.params;
        let (root, scale, oct, range) = (p.root.get() as usize, p.scale.get() as usize, p.octave.get() as i32, p.range.get() as i32);
        const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        vec![
            ("Notes", (if p.on.load(Ordering::Relaxed) { "On" } else { "Off" }).into(), p.on.load(Ordering::Relaxed) as u8 as f32),
            ("Root", NAMES[root.min(11)].into(), root as f32 / 11.0),
            ("Scale", SCALES[scale.min(3)].0.into(), scale as f32 / 3.0),
            ("Octave", format!("{oct}"), (oct - 1) as f32 / 6.0),
            ("Range", format!("{range} oct"), (range - 1) as f32 / 2.0),
        ]
    }

    fn adjust_extra(&self, i: usize, d: i32) {
        let p = &self.params;
        let step = |a: &AtomicF32, lo: f32, hi: f32| a.set((a.get() + d as f32).clamp(lo, hi));
        match i {
            0 => p.on.store(d > 0, Ordering::Relaxed),
            1 => p.root.set((p.root.get() + d as f32).rem_euclid(12.0)),
            2 => step(&p.scale, 0.0, 3.0),
            3 => step(&p.octave, 1.0, 7.0),
            _ => step(&p.range, 1.0, 3.0),
        }
    }

    fn set_extra(&self, label: &str, n: f32) {
        let p = &self.params;
        match label {
            "Notes" => p.on.store(n >= 0.5, Ordering::Relaxed),
            "Root" => p.root.set((n * 11.0).round()),
            "Scale" => p.scale.set((n * 3.0).round()),
            "Octave" => p.octave.set((n * 6.0).round() + 1.0),
            "Range" => p.range.set((n * 2.0).round() + 1.0),
            _ => {}
        }
    }

    fn audio(&self, bank: &Arc<Bank>) -> Option<Box<dyn AudioExtra>> {
        let out = self.notes.lock().ok()?.take()?;
        let idx = |l: &str| bank.index_of(l).unwrap_or(0);
        Some(Box::new(GestureNotes {
            out,
            params: Arc::clone(&self.params),
            pinch: [idx("L Pinching"), idx("R Pinching")],
            y: [idx("L Y"), idx("R Y")],
            depth: [idx("L Depth"), idx("R Depth")],
            swipe: [idx("Swipe Left"), idx("Swipe Right"), idx("Swipe Up"), idx("Swipe Down")],
            held: [None, None],
            seen: [0; 4],
        }))
    }
}

/// Plays a note while a hand pinches, and a chord tone for each swipe. Atomics in, `NoteOut` calls out.
struct GestureNotes {
    out: NoteOut,
    params: Arc<NoteParams>,
    pinch: [usize; 2],
    y: [usize; 2],
    depth: [usize; 2],
    swipe: [usize; 4],
    held: [Option<u8>; 2],
    seen: [u32; 4],
}

impl AudioExtra for GestureNotes {
    fn process(&mut self, bank: &Bank, frames: usize, sample_rate: f32) {
        let p = &self.params;
        let on = p.on.load(Ordering::Relaxed);
        let (root, scale, oct, range) = (p.root.get() as i32, p.scale.get() as usize, p.octave.get() as i32, p.range.get() as i32);
        for h in 0..2 {
            let pinching = on && bank.chans[self.pinch[h]].val.get() > 0.5;
            match (pinching, self.held[h]) {
                (true, None) => {
                    let n = note_for(bank.chans[self.y[h]].val.get(), root, scale, oct, range);
                    let vel = (40.0 + 87.0 * bank.chans[self.depth[h]].val.get()) as u8;
                    self.out.note_on(n, vel);
                    self.held[h] = Some(n);
                }
                (false, Some(n)) => {
                    self.out.note_off(n);
                    self.held[h] = None;
                }
                _ => {}
            }
        }
        // Swipes play chord tones: left the root, right the fifth, up the octave, down the third.
        let degrees = [0usize, 4, 7, 2];
        for k in 0..4 {
            let f = bank.chans[self.swipe[k]].fired.load(Ordering::Relaxed);
            if f != self.seen[k] {
                self.seen[k] = f;
                if on {
                    let sc = SCALES[scale.min(3)].1;
                    let d = if k == 2 { sc.len() } else { degrees[k].min(sc.len() - 1) };
                    let n = ((oct + 1) * 12 + root + (d / sc.len()) as i32 * 12 + sc[d % sc.len()]).clamp(0, 127) as u8;
                    self.out.trigger(n, 100, (0.15 * sample_rate) as u32);
                }
            }
        }
        self.out.advance(frames as u32);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<ModBus> = ctx.get();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let save = (!cfg!(test)).then(|| root.join(format!("saves/camera_ai/{}.json", crate::util::instance::save_key(ID))));
    Box::new(CamApp::new(Box::new(GestureKind::new(ctx.try_get())), crate::camera_ai::hub::global(), modbus, root, save))
}
