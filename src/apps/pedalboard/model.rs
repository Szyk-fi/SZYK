//! Everything the board remembers or measures that has no screen of its own: scenes (the whole board as a
//! snapshot, saved as JSON), the factory scenes, the tap-tempo clock and the tuner's pitch detector.

use super::capture::{is_capture, CapRef};
use super::defs::*;
use super::engine::*;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

pub const SCENES: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct SlotSnap {
    pub id: String,
    pub bypass: bool,
    pub aux: bool,
    pub lane: u8,
    pub bounce: bool,
    pub top: bool,
    pub tap: bool,
    pub v: [f32; MAXP],
    pub src: [u8; MAXP],
    pub fall: [bool; MAXP],
    pub toe: [f32; MAXP],
    /// Capture pedals: which `.nam` file the pedal holds (by name, size and hash), kept even when the file is not on this card.
    pub cap: Option<CapRef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub name: String,
    pub parallel: bool,
    pub bal: f32,
    pub input: f32,
    pub output: f32,
    pub bpm: f32,
    pub order: [usize; SLOTS],
    pub slots: Vec<Option<SlotSnap>>,
    /// Stereo: output mode (0 mono, 1 stereo, 2 ping / spread), width, balance, lane split. Scenes saved before stereo
    /// existed have none of these and load as plain stereo.
    pub out_mode: u8,
    pub width: f32,
    pub pan: f32,
    pub split: bool,
}

impl Scene {
    pub fn capture(sh: &Shared, name: &str) -> Scene {
        let slots = (0..SLOTS)
            .map(|i| {
                let s = &sh.slots[i];
                let k = s.kind.load(Ordering::Acquire);
                if k == EMPTY {
                    return None;
                }
                Some(SlotSnap {
                    id: all()[k].id.to_string(),
                    bypass: s.bypass.load(Ordering::Relaxed),
                    aux: s.aux.load(Ordering::Relaxed),
                    lane: s.lane.load(Ordering::Relaxed),
                    bounce: s.bounce.load(Ordering::Relaxed),
                    top: s.sweep_top.load(Ordering::Relaxed),
                    tap: s.tap_ramp.load(Ordering::Relaxed),
                    v: std::array::from_fn(|j| s.v[j].get()),
                    src: std::array::from_fn(|j| s.src[j].load(Ordering::Relaxed)),
                    fall: std::array::from_fn(|j| s.fall[j].load(Ordering::Relaxed)),
                    toe: std::array::from_fn(|j| s.toe[j].get()),
                    cap: if is_capture(all()[k]) { s.nam.wanted() } else { None },
                })
            })
            .collect();
        Scene {
            name: name.to_string(),
            parallel: sh.parallel.load(Ordering::Relaxed),
            bal: sh.bal.get(),
            input: sh.in_norm.get(),
            output: sh.out_norm.get(),
            bpm: sh.bpm.get(),
            order: std::array::from_fn(|i| sh.order[i].load(Ordering::Relaxed)),
            slots,
            out_mode: sh.out_mode.load(Ordering::Relaxed),
            width: sh.width.get(),
            pan: sh.pan.get(),
            split: sh.split.load(Ordering::Relaxed),
        }
    }

    /// Put this scene on the board. Pedals that are already in place with the same type keep their DSP (and
    /// their tails); only the controls change, so recalling a scene is a click-free parameter move.
    pub fn apply(&self, sh: &Shared) {
        for i in 0..SLOTS {
            let snap = self.slots.get(i).and_then(|s| s.as_ref());
            let want = snap.and_then(|s| by_id(&s.id)).unwrap_or(EMPTY);
            let have = sh.slots[i].kind.load(Ordering::Acquire);
            if want != have {
                sh.load(i, want, true);
            }
            let (Some(s), true) = (snap, want != EMPTY) else { continue };
            let ss = &sh.slots[i];
            for j in 0..MAXP {
                ss.v[j].set(s.v[j].clamp(0.0, 1.0));
                ss.src[j].store(s.src[j].min(5), Ordering::Relaxed);
                ss.fall[j].store(s.fall[j], Ordering::Relaxed);
                ss.toe[j].set(s.toe[j]);
            }
            ss.bypass.store(s.bypass, Ordering::Relaxed);
            ss.aux.store(s.aux, Ordering::Relaxed);
            ss.lane.store(s.lane.min(1), Ordering::Relaxed);
            ss.bounce.store(s.bounce, Ordering::Relaxed);
            ss.sweep_top.store(s.top, Ordering::Relaxed);
            ss.tap_ramp.store(s.tap, Ordering::Relaxed);
            if is_capture(all()[want]) {
                ss.nam.sync(s.cap.clone());
            }
        }
        let mut seen = [false; SLOTS];
        let mut ord = Vec::with_capacity(SLOTS);
        for &o in self.order.iter() {
            if o < SLOTS && !seen[o] {
                seen[o] = true;
                ord.push(o);
            }
        }
        for (i, s) in seen.iter().enumerate() {
            if !s {
                ord.push(i);
            }
        }
        for (k, o) in ord.iter().enumerate() {
            sh.order[k].store(*o, Ordering::Relaxed);
        }
        sh.parallel.store(self.parallel, Ordering::Relaxed);
        sh.bal.set(self.bal.clamp(0.0, 1.0));
        sh.in_norm.set(self.input.clamp(0.0, 1.0));
        sh.out_norm.set(self.output.clamp(0.0, 1.0));
        sh.bpm.set(self.bpm.clamp(30.0, 300.0));
        sh.out_mode.store(self.out_mode.min(2), Ordering::Relaxed);
        sh.width.set(self.width.clamp(0.0, 1.0));
        sh.pan.set(self.pan.clamp(0.0, 1.0));
        sh.split.store(self.split, Ordering::Relaxed);
    }

    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name, "parallel": self.parallel, "bal": self.bal, "in": self.input, "out": self.output, "bpm": self.bpm,
            "mode": self.out_mode, "width": self.width, "pan": self.pan, "split": self.split,
            "order": self.order.to_vec(),
            "slots": self.slots.iter().map(|s| match s {
                None => Value::Null,
                Some(s) => {
                    let mut o = json!({
                        "id": s.id, "bypass": s.bypass, "aux": s.aux, "lane": s.lane, "bounce": s.bounce, "top": s.top, "tap": s.tap,
                        "v": s.v.to_vec(), "src": s.src.to_vec(), "fall": s.fall.to_vec(), "toe": s.toe.to_vec(),
                    });
                    if let Some(c) = &s.cap {
                        o["cap"] = c.to_json();
                    }
                    o
                }
            }).collect::<Vec<_>>(),
        })
    }

    pub fn from_json(v: &Value) -> Option<Scene> {
        let f = |k: &str, d: f32| v.get(k).and_then(|x| x.as_f64()).map_or(d, |x| x as f32);
        let name = v.get("name")?.as_str()?.chars().take(16).collect::<String>();
        let mut order: [usize; SLOTS] = std::array::from_fn(|i| i);
        if let Some(a) = v.get("order").and_then(|o| o.as_array()) {
            for (i, x) in a.iter().take(SLOTS).enumerate() {
                order[i] = x.as_u64().map_or(i, |x| (x as usize).min(SLOTS - 1));
            }
        }
        let mut slots = Vec::new();
        for i in 0..SLOTS {
            let s = v.get("slots").and_then(|a| a.get(i)).filter(|s| s.is_object());
            slots.push(s.and_then(|s| {
                let id = s.get("id")?.as_str()?.to_string();
                let kind = by_id(&id)?;
                let arr = |k: &str| -> Vec<f64> { s.get(k).and_then(|a| a.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default() };
                let (av, asrc, afall, atoe) = (arr("v"), arr("src"), s.get("fall").and_then(|a| a.as_array()).cloned().unwrap_or_default(), arr("toe"));
                let b = |k: &str, d: bool| s.get(k).and_then(|x| x.as_bool()).unwrap_or(d);
                Some(SlotSnap {
                    id, bypass: b("bypass", true), aux: b("aux", false), lane: s.get("lane").and_then(|x| x.as_u64()).unwrap_or(0).min(1) as u8,
                    bounce: b("bounce", false), top: b("top", true), tap: b("tap", false),
                    v: std::array::from_fn(|j| av.get(j).map_or(0.5, |x| (*x as f32).clamp(0.0, 1.0))),
                    src: std::array::from_fn(|j| asrc.get(j).map_or(0, |x| (*x as u8).min(5))),
                    fall: std::array::from_fn(|j| afall.get(j).and_then(|x| x.as_bool()).unwrap_or(false)),
                    toe: std::array::from_fn(|j| atoe.get(j).map_or(-1.0, |x| *x as f32)),
                    cap: if is_capture(all()[kind]) { s.get("cap").and_then(CapRef::from_json) } else { None },
                })
            }));
        }
        Some(Scene { name, parallel: v.get("parallel").and_then(|x| x.as_bool()).unwrap_or(false), bal: f("bal", 0.5), input: f("in", 0.5), output: f("out", 0.7), bpm: f("bpm", 100.0), order, slots,
            out_mode: v.get("mode").and_then(|x| x.as_u64()).map_or(1, |x| (x as u8).min(2)), width: f("width", 0.5).clamp(0.0, 1.0), pan: f("pan", 0.5).clamp(0.0, 1.0),
            split: v.get("split").and_then(|x| x.as_bool()).unwrap_or(false) })
    }
}

// ----------------------------------------------------------------------------------------------- factory scenes

struct Link(&'static str, bool, &'static [(&'static str, f32)]);

fn chain(name: &str, links: &[Link], bpm: f32) -> Scene {
    let mut slots: Vec<Option<SlotSnap>> = vec![None; SLOTS];
    for (i, l) in links.iter().enumerate().take(SLOTS) {
        let Some(k) = by_id(l.0) else { continue };
        let def = all()[k];
        let mut v = def.defaults();
        for (n, x) in l.2 {
            if let Some(j) = def.ctls.iter().position(|c| c.name == *n) {
                v[j] = match def.ctls[j].kind {
                    Kind::Sw(lab) => (*x).round().clamp(0.0, (lab.len() - 1) as f32) / (lab.len() - 1) as f32,
                    Kind::Knob(_) => x.clamp(0.0, 1.0),
                };
            }
        }
        v[RAMP] = 0.4;
        slots[i] = Some(SlotSnap {
            id: l.0.to_string(), bypass: !l.1, aux: false, lane: 0, bounce: false, top: true, tap: false,
            v, src: [0; MAXP], fall: [false; MAXP], toe: [-1.0; MAXP], cap: None,
        });
    }
    Scene { name: name.to_string(), parallel: false, bal: 0.5, input: 0.5, output: 0.7, bpm, order: std::array::from_fn(|i| i), slots, out_mode: 1, width: 0.5, pan: 0.5, split: false }
}

pub fn factory_scenes() -> Vec<Scene> {
    vec![
        chain("Clean Sheen", &[Link("opto_level", true, &[("PEAK REDUCTION", 0.35)]), Link("chorale", true, &[("RATE", 0.3), ("DEPTH", 0.45)]), Link("spring_tank", true, &[("MIX", 0.3)])], 100.0),
        chain("Blues Crunch", &[Link("gilded_boost", true, &[("GAIN", 0.3)]), Link("amber_drive", true, &[("DRIVE", 0.45), ("TONE", 0.55)]), Link("tape_echo", true, &[("TIME", 0.35), ("REPEATS", 0.3), ("ECHO", 0.3)]), Link("spring_tank", true, &[("MIX", 0.35)])], 96.0),
        chain("Lead Singer", &[Link("squeeze_comp", true, &[("SENSITIVITY", 0.5)]), Link("amber_drive", true, &[("DRIVE", 0.7), ("LEVEL", 0.6)]), Link("clean_delay", true, &[("E.LEVEL", 0.3), ("F.BACK", 0.3)]), Link("plate_hall", true, &[("MIX", 0.25)])], 110.0),
        chain("Ambient Bloom", &[Link("gilded_boost", true, &[("GAIN", 0.25)]), Link("warble_vinyl", true, &[("MIX", 0.4), ("WARP", 0.5)]), Link("interval_echo", true, &[("MIX", 0.4), ("REGEN", 0.45)]), Link("shimmer_cloud", true, &[("MIX", 0.45), ("DECAY", 0.8)])], 72.0),
        chain("Heavy Wall", &[Link("rodent_dist", true, &[("DISTORTION", 0.75), ("FILTER", 0.3)]), Link("wall_fuzz", true, &[("SUSTAIN", 0.7)]), Link("dual_space", true, &[("MIX", 0.2)])], 90.0),
        chain("Funk Quack", &[Link("squeeze_comp", true, &[("SENSITIVITY", 0.6), ("OUTPUT", 0.6)]), Link("quack_filter", true, &[("SENSITIVITY", 0.6)]), Link("phase_four", false, &[]), Link("plate_hall", false, &[])], 104.0),
        chain("Lo-Fi Dream", &[Link("tape_loss", true, &[("WOW", 0.45), ("FAILURE", 0.3)]), Link("pulse_trem", true, &[("RATE", 0.3)]), Link("slow_wash", true, &[("MIX", 0.4)])], 80.0),
        chain("Psych Swirl", &[Link("round_fuzz", true, &[("FUZZ", 0.7)]), Link("swirl_vibe", true, &[("SPEED", 0.4)]), Link("reverse_echo", true, &[("MIX", 0.35)]), Link("spring_tank", true, &[("MIX", 0.4), ("DECAY", 0.6)])], 88.0),
    ]
}

// ----------------------------------------------------------------------------------------------- persistence

/// The app's folder under the saves root (`PORTAMAX_SAVES_DIR`, else the project's `saves/`). `key` comes from
/// `util::instance::save_key(` so a copy of the app keeps its own scenes.
pub fn saves_dir(key: &str) -> std::path::PathBuf {
    let root = std::env::var_os("PORTAMAX_SAVES_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves")));
    root.join(key)
}

/// The eight scene slots: what the player saved, with the factory scene filling any slot never written.
pub fn load_scenes(dir: &std::path::Path) -> Vec<Scene> {
    let mut out = factory_scenes();
    if let Ok(text) = std::fs::read_to_string(dir.join("scenes.json")) {
        if let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&text) {
            for (i, v) in a.iter().take(SCENES).enumerate() {
                if let Some(s) = Scene::from_json(v) {
                    out[i] = s;
                }
            }
        }
    }
    out
}

fn write_atomic(p: &std::path::Path, text: String) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, p)
}

pub fn save_scenes(dir: &std::path::Path, scenes: &[Scene]) -> std::io::Result<()> {
    write_atomic(&dir.join("scenes.json"), serde_json::to_string_pretty(&Value::Array(scenes.iter().map(|s| s.to_json()).collect()))?)
}

/// The board as it was left (restored on the next start).
pub fn load_board(dir: &std::path::Path) -> Option<Scene> {
    let text = std::fs::read_to_string(dir.join("board.json")).ok()?;
    Scene::from_json(&serde_json::from_str::<Value>(&text).ok()?)
}

pub fn save_board(dir: &std::path::Path, s: &Scene) -> std::io::Result<()> {
    write_atomic(&dir.join("board.json"), serde_json::to_string_pretty(&s.to_json())?)
}

// ----------------------------------------------------------------------------------------------- tap tempo

#[derive(Default)]
pub struct TapTempo {
    taps: Vec<f64>,
}
impl TapTempo {
    /// A tap at time `t` (seconds). Returns the new tempo once two taps are in; a gap over two seconds starts over.
    pub fn tap(&mut self, t: f64) -> Option<f32> {
        if self.taps.last().is_some_and(|l| t - l > 2.0 || t < *l) {
            self.taps.clear();
        }
        self.taps.push(t);
        if self.taps.len() > 5 {
            self.taps.remove(0);
        }
        if self.taps.len() < 2 {
            return None;
        }
        let span = self.taps[self.taps.len() - 1] - self.taps[0];
        let beat = span / (self.taps.len() - 1) as f64;
        Some((60.0 / beat).clamp(30.0, 300.0) as f32)
    }
}

// ----------------------------------------------------------------------------------------------- tuner

#[derive(Clone, Copy, Debug)]
pub struct Pitch {
    pub hz: f32,
    pub note: usize,
    pub cents: f32,
    pub midi: i32,
}
pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// YIN pitch detection (de Cheveigne and Kawahara) on a window of mono samples at `sr`. Works on a 2x decimated copy so
/// the low E of a bass-tuned guitar (41 Hz) still fits in the window.
pub fn detect(x: &[f32], sr: f32, a4: f32) -> Option<Pitch> {
    let n = x.len() / 2;
    if n < 512 {
        return None;
    }
    let d: Vec<f32> = (0..n).map(|i| 0.5 * (x[2 * i] + x[2 * i + 1])).collect();
    let rate = sr / 2.0;
    let rms = (d.iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt();
    if rms < 0.004 {
        return None;
    }
    let w = n / 2;
    let tmax = ((rate / 38.0) as usize).min(w - 1);
    let tmin = (rate / 1400.0) as usize;
    let mut diff = vec![0.0f32; tmax + 1];
    for tau in 1..=tmax {
        let mut s = 0.0;
        for i in 0..w {
            let e = d[i] - d[i + tau];
            s += e * e;
        }
        diff[tau] = s;
    }
    let mut cm = vec![1.0f32; tmax + 1];
    let mut run = 0.0;
    for tau in 1..=tmax {
        run += diff[tau];
        cm[tau] = if run > 0.0 { diff[tau] * tau as f32 / run } else { 1.0 };
    }
    let mut tau = tmin.max(2);
    let mut found = None;
    while tau < tmax {
        if cm[tau] < 0.15 {
            while tau + 1 < tmax && cm[tau + 1] < cm[tau] {
                tau += 1;
            }
            found = Some(tau);
            break;
        }
        tau += 1;
    }
    let t = found?;
    // parabolic refinement
    let (a, b, c) = (cm[t - 1], cm[t], cm[(t + 1).min(tmax)]);
    let den = a - 2.0 * b + c;
    let off = if den.abs() > 1e-9 { 0.5 * (a - c) / den } else { 0.0 };
    let hz = rate / (t as f32 + off.clamp(-1.0, 1.0));
    if !hz.is_finite() || hz < 30.0 {
        return None;
    }
    let semis = 12.0 * (hz / a4).log2() + 69.0;
    let midi = semis.round() as i32;
    Some(Pitch { hz, note: midi.rem_euclid(12) as usize, cents: (semis - midi as f32) * 100.0, midi })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use crate::util::AtomicF32;

    fn shared() -> Shared {
        Shared::new(std::array::from_fn(|_| Arc::new(AtomicF32::new(0.0))))
    }

    #[test]
    fn factory_scenes_name_real_pedals_and_controls() {
        for sc in factory_scenes() {
            assert_eq!(sc.slots.len(), SLOTS);
            assert!(sc.slots.iter().flatten().count() >= 3, "{} is nearly empty", sc.name);
        }
        // every control name used above resolves (a typo would silently leave the default)
        let src = include_str!("model.rs");
        for l in src.lines().filter(|l| l.contains("Link(\"")) {
            let mut rest = l;
            while let Some(i) = rest.find("Link(\"") {
                rest = &rest[i + 6..];
                let id = &rest[..rest.find('"').unwrap()];
                let k = by_id(id).unwrap_or_else(|| panic!("unknown pedal {id}"));
                let end = rest.find("]),").or(rest.find("&[])")).unwrap_or(rest.len());
                let mut seg = &rest[..end];
                while let Some(q) = seg.find("(\"") {
                    seg = &seg[q + 2..];
                    let name = &seg[..seg.find('"').unwrap()];
                    assert!(all()[k].ctls.iter().any(|c| c.name == name), "{id} has no control {name}");
                }
            }
        }
    }

    #[test]
    fn scenes_round_trip_through_json_and_the_board() {
        let sh = shared();
        for (i, sc) in factory_scenes().iter().enumerate() {
            sc.apply(&sh);
            let cap = Scene::capture(&sh, &sc.name);
            let back = Scene::from_json(&cap.to_json()).expect("parses");
            assert_eq!(cap, back, "scene {i} changed through JSON");
            assert_eq!(cap.slots.iter().flatten().count(), sc.slots.iter().flatten().count());
        }
    }

    #[test]
    fn a_broken_scene_file_is_ignored_not_trusted() {
        assert!(Scene::from_json(&json!({"nope": 1})).is_none());
        let s = Scene::from_json(&json!({"name": "x", "order": [99, 99, 1], "slots": [{"id": "no_such_pedal"}, {"id": "amber_drive", "v": [7.0, -3.0]}]})).unwrap();
        assert!(s.slots[0].is_none());
        let a = s.slots[1].as_ref().unwrap();
        assert_eq!((a.v[0], a.v[1]), (1.0, 0.0));
        let sh = shared();
        s.apply(&sh);
        let mut ord: Vec<usize> = sh.order.iter().map(|o| o.load(Ordering::Relaxed)).collect();
        ord.sort();
        assert_eq!(ord, (0..SLOTS).collect::<Vec<_>>(), "the order stays a permutation");
    }

    #[test]
    fn tap_tempo_averages_and_restarts() {
        let mut t = TapTempo::default();
        assert!(t.tap(0.0).is_none());
        let b = t.tap(0.5).unwrap();
        assert!((b - 120.0).abs() < 0.1);
        let b = t.tap(1.0).unwrap();
        assert!((b - 120.0).abs() < 0.1);
        assert!(t.tap(10.0).is_none(), "a long gap starts a new count");
    }

    #[test]
    fn the_tuner_names_open_strings_within_a_few_cents() {
        for (hz, midi) in [(82.41f32, 40), (110.0, 45), (146.83, 50), (196.0, 55), (246.94, 59), (329.63, 64), (41.2, 28)] {
            let x: Vec<f32> = (0..4096).map(|n| 0.4 * (std::f32::consts::TAU * hz * n as f32 / 48000.0).sin() + 0.15 * (std::f32::consts::TAU * 2.0 * hz * n as f32 / 48000.0).sin()).collect();
            let p = detect(&x, 48000.0, 440.0).unwrap_or_else(|| panic!("no pitch for {hz}"));
            assert_eq!(p.midi, midi, "{hz} Hz read as {:?}", p);
            assert!(p.cents.abs() < 6.0, "{hz} Hz is {:.1} cents off", p.cents);
        }
        assert!(detect(&vec![0.0; 4096], 48000.0, 440.0).is_none());
    }
}
