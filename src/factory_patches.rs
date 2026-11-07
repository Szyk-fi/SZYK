//! The five bundled "Rove patch book" patches (Garden, Acid Line, Beat Factory, Drift Cathedral,
//! Orchestra Shredder): the generator that builds them with the real Patch model, and the tests that
//! check every box and cable against the real apps. The files themselves are
//! `assets/factory_patches/*.json` (read by `patch::seed_factory`); `docs/PATCH_BOOK.md` has the
//! placeholder -> app mapping. Regenerate with
//! `cargo test --release --bin portamax-sim factory_patches::tests::regenerate -- --ignored`.
#![cfg(test)]

use crate::app::Param;
use crate::instances::next_name;
use crate::instances::tests::{fx, Fx};
use crate::patch::{Link, Patch};
use std::collections::HashMap;

/// A starting setting: a position 0..1, or a word the shown value must contain (found by sweeping the control).
#[derive(Clone, Copy)]
pub enum W {
    N(f32),
    T(&'static str),
}

struct Bx {
    base: &'static str,
    copy: bool,
    x: f32,
    y: f32,
    sets: &'static [(&'static str, W)],
}

struct Spec {
    id: &'static str,
    name: &'static str,
    boxes: Vec<Bx>,
    notes: Vec<(&'static str, &'static str)>,
    /// (source, effect, input of the effect): Warps has two, 0 carrier and 1 modulator.
    audio: Vec<(&'static str, &'static str, usize)>,
    /// (source, target, depth, invert); names start with the app's installed name ("Peaks: Out A").
    mods: Vec<(&'static str, &'static str, f32, bool)>,
    /// Apps whose own audio is a control signal (an envelope, an LFO): off the Mixer.
    cut: Vec<&'static str>,
}

fn b(base: &'static str, copy: bool, x: f32, y: f32, sets: &'static [(&'static str, W)]) -> Bx {
    Bx { base, copy, x, y, sets }
}

use W::{N, T};

/// Settings of the installed (non-copy) apps, saved in the patch and applied when it opens.
const MARBLES_GARDEN: &[(&str, W)] = &[("Jitter", N(0.55)), ("Deja Vu", N(0.30))];
/// 128 BPM on Pam's 40..300 clock.
/// plus swing 54% on the four drum lanes: Pam's swing is per channel (saved as "Ch N Swing"), and a swing of s
/// makes the first step of a pair last (1 + s) / 2, so 54% is s = 0.08.
const PAMS_128: &[(&str, W)] = &[
    ("Clock", N(88.0 / 260.0)),
    ("Ch 1 Swing", T("0.08")), ("Ch 2 Swing", T("0.08")), ("Ch 3 Swing", T("0.08")), ("Ch 4 Swing", T("0.08")),
];

fn specs() -> Vec<Spec> {
    vec![
        Spec {
            id: "garden",
            name: "Garden",
            boxes: vec![
                b("Marbles", false, 30.0, 40.0, MARBLES_GARDEN),
                b("Stages", true, 30.0, 230.0, &[("Preset", T("free lfo"))]),
                b("Tides", true, 260.0, 230.0, &[("Range", T("low"))]),
                b("Peaks", true, 260.0, 40.0, &[("A Function", T("envelope")), ("B Function", T("envelope"))]),
                b("Plaits", true, 490.0, 40.0, &[("Root", T("D")), ("Scale", T("dorian"))]),
                b("Rings", true, 490.0, 230.0, &[("Structure", N(0.4)), ("Polyphony", T("4"))]),
                b("Clouds", true, 720.0, 40.0, &[("Dry/Wet", N(0.4))]),
                // Stand-ins for the book's Branches (Chance) and Quantizer (Scale Snap): D Dorian.
                b("Chance", false, 30.0, 420.0, &[("Probability 1", N(0.5))]),
                b("Scale Snap", false, 260.0, 420.0, &[("Scale", T("dorian")), ("Root", T("D"))]),
            ],
            notes: vec![("Marbles", "Plaits")],
            audio: vec![("Plaits", "Clouds", 0)],
            mods: vec![
                ("Marbles: T1", "Chance: Clock 1", 0.8, false),
                ("Chance: A 1", "Peaks: Trig A", 0.8, false),
                ("Chance: B 1", "Peaks: Trig B", 0.8, false),
                ("Chance: B 1", "Rings: Trig", 0.8, false),
                ("Marbles: X2", "Scale Snap: In", 1.0, false),
                ("Scale Snap: Out", "Rings: V/Oct", 1.0, false),
                ("Marbles: T2", "Clouds: Freeze Gate", 0.8, false),
                ("Peaks: Out A", "Plaits: Level", 1.0, false),
                ("Peaks: Out B", "Rings: Level", 1.0, false),
                ("Tides: Out 1", "Plaits: Morph", 0.6, false),
                ("Tides: Out 2", "Plaits: Timbre", 0.5, false),
                ("Stages: Value", "Clouds: Position", 0.6, false),
            ],
            cut: vec!["Peaks", "Tides", "Stages"],
        },
        Spec {
            id: "acid-line",
            name: "Acid Line",
            boxes: vec![
                b("Turing Machine", false, 30.0, 40.0, &[]),
                b("Peaks", true, 260.0, 230.0, &[("A Function", T("envelope")), ("B Function", T("envelope"))]),
                b("Braids", true, 260.0, 40.0, &[("Shape", T("csaw")), ("Timbre", N(0.45))]),
                b("Warps", true, 490.0, 40.0, &[("Int. Osc", T("off")), ("Algorithm", T("crossfold"))]),
                b("Vector Filter", true, 720.0, 40.0, &[("Cutoff", N(0.3)), ("Resonance", N(0.7)), ("Drive", N(0.25))]),
                b("Clouds", true, 720.0, 230.0, &[("Mode", T("looping delay")), ("Feedback", N(0.45)), ("Dry/Wet", N(1.0))]),
                // The book's Branches "drops some" sweeps: 80% of the pulses pass.
                b("Chance", false, 30.0, 230.0, &[("Probability 1", N(0.8))]),
            ],
            notes: vec![("Turing Machine", "Braids")],
            audio: vec![("Braids", "Warps", 0), ("Warps", "Vector Filter", 0), ("Vector Filter", "Clouds", 0)],
            mods: vec![
                ("Turing Machine: Pulse", "Chance: Clock 1", 0.8, false),
                ("Chance: A 1", "Peaks: Trig A", 0.8, false),
                ("Chance: A 1", "Peaks: Trig B", 0.8, false),
                ("Peaks: Out A", "Vector Filter: Cutoff", 0.7, false),
                ("Peaks: Out B", "Braids: Level", 1.0, false),
                ("Turing Machine: Exp CV", "Vector Filter: Cutoff", 0.3, false),
            ],
            cut: vec!["Peaks"],
        },
        Spec {
            id: "beat-factory",
            name: "Beat Factory",
            boxes: vec![
                b("Pam's Workout", false, 30.0, 40.0, PAMS_128),
                b("Marbles", false, 30.0, 230.0, &[]),
                b("Tides", true, 260.0, 420.0, &[("Range", T("low"))]),
                b("Peaks", true, 260.0, 40.0, &[("A Function", T("bass")), ("B Function", T("snare")), ("A Pot 1", N(0.45)), ("B Pot 1", N(0.55))]),
                b("Plaits", true, 260.0, 230.0, &[("Engine", T("hi-hat")), ("Decay", N(0.25))]),
                b("Clouds", true, 490.0, 40.0, &[("Dry/Wet", N(0.2)), ("Size", N(0.3))]),
                // The book's Branches on the snare fill lane: 25% chance.
                b("Chance", false, 490.0, 230.0, &[("Probability 1", N(0.25))]),
            ],
            notes: vec![],
            audio: vec![("Peaks", "Clouds", 0)],
            mods: vec![
                ("Pam's Workout: Ch 1", "Peaks: Trig A", 0.8, false),
                ("Pam's Workout: Ch 2", "Peaks: Trig B", 0.8, false),
                ("Pam's Workout: Ch 4", "Chance: Clock 1", 0.8, false),
                ("Chance: A 1", "Peaks: Trig B", 0.8, false),
                ("Pam's Workout: Ch 3", "Plaits: Trig", 0.8, false),
                ("Marbles: X1", "Plaits: Level", 0.3, false),
                ("Tides: Out 1", "Plaits: Decay", 0.3, false),
            ],
            cut: vec!["Tides"],
        },
        Spec {
            id: "drift-cathedral",
            name: "Drift Cathedral",
            boxes: vec![
                b("Marbles", false, 30.0, 40.0, &[]),
                b("Stages", true, 30.0, 230.0, &[("Preset", T("sequencer"))]),
                b("Tides", true, 260.0, 420.0, &[("Range", T("low"))]),
                b("Elements", true, 260.0, 40.0, &[("Bow", N(0.4)), ("Contour", N(0.6))]),
                b("Braids", true, 260.0, 230.0, &[("Shape", T("sine/triangle")), ("Decay", N(0.9))]),
                b("Rings", true, 490.0, 230.0, &[("Damping", N(0.3))]),
                b("Warps", true, 490.0, 40.0, &[("Algorithm", T("crossfade"))]),
                b("Clouds", true, 720.0, 40.0, &[("Texture", N(0.6)), ("Reverb", N(0.85)), ("Dry/Wet", N(0.5))]),
                // The book's Quantizer: D Lydian.
                b("Scale Snap", false, 30.0, 420.0, &[("Scale", T("lydian")), ("Root", T("D"))]),
            ],
            notes: vec![("Marbles", "Elements")],
            audio: vec![("Elements", "Warps", 0), ("Braids", "Warps", 1), ("Warps", "Clouds", 0)],
            mods: vec![
                ("Stages: Value", "Scale Snap: In", 0.4, false),
                ("Scale Snap: Out", "Braids: V/Oct", 1.0, false),
                ("Marbles: T1", "Braids: Trig", 0.8, false),
                ("Marbles: T2", "Rings: Trig", 0.8, false),
                ("Marbles: X1", "Rings: V/Oct", 1.0, false),
                ("Marbles: Y", "Elements: Level", 0.8, false),
                ("Tides: Out 1", "Warps: Timbre", 0.5, false),
                ("Tides: Out 2", "Clouds: Position", 0.6, false),
            ],
            cut: vec!["Stages", "Tides"],
        },
        Spec {
            id: "orchestra-shredder",
            name: "Orch Shredder",
            boxes: vec![
                b("Slicer", false, 30.0, 40.0, &[]),
                b("Pam's Workout", false, 30.0, 230.0, &[]),
                b("Tides", true, 260.0, 420.0, &[("Range", T("low"))]),
                b("Warps", true, 260.0, 40.0, &[("Algorithm", T("vocoder")), ("Int. Osc", T("on")), ("Osc Wave", T("saw"))]),
                b("Clouds", true, 260.0, 230.0, &[("Density", N(0.65))]),
                b("Vector Filter", true, 490.0, 40.0, &[("Resonance", N(0.8))]),
                // The book's Branches: mutes a stem at random, probability 50%.
                b("Chance", false, 490.0, 230.0, &[("Probability 1", N(0.5))]),
            ],
            notes: vec![],
            audio: vec![("Slicer", "Warps", 1), ("Slicer", "Clouds", 0), ("Slicer", "Vector Filter", 0)],
            mods: vec![
                ("Pam's Workout: Ch 1", "Slicer: Trig", 0.8, false),
                ("Pam's Workout: Ch 2", "Chance: Clock 1", 0.8, false),
                ("Chance: A 1", "Slicer: Level", 1.0, false),
                ("Tides: Out 1", "Clouds: Position", 0.7, false),
            ],
            cut: vec!["Tides"],
        },
    ]
}

/// Sweeps control `label` until its shown value is `word` (else starts with it, else holds it) and returns the position.
fn find_norm(app: &mut dyn crate::app::App, label: &str, word: &str) -> Option<f32> {
    let want = word.to_lowercase();
    let mut shown = Vec::new();
    for k in 0..=400 {
        let n = k as f32 / 400.0;
        app.restore_params(&[Param { label: label.into(), value: String::new(), norm: Some(n) }]);
        shown.push((n, app.instance_params().into_iter().find(|p| p.label == label)?.value.to_lowercase()));
    }
    let by = |f: &dyn Fn(&str) -> bool| shown.iter().find(|(_, v)| f(v)).map(|(n, _)| *n);
    by(&|v| v == want).or_else(|| by(&|v| v.starts_with(&want))).or_else(|| by(&|v| v.contains(&want)))
}

pub struct Built {
    pub patch: Patch,
    /// One line per setting: what was asked and what the app shows (or that it could not be set).
    pub settings: Vec<String>,
    pub cables: usize,
}

fn resolve(map: &HashMap<&str, String>, s: &str) -> String {
    match s.split_once(": ") {
        Some((head, rest)) => format!("{}: {rest}", map.get(head).map_or(head, |s| s.as_str())),
        None => map.get(s).cloned().unwrap_or_else(|| s.to_string()),
    }
}

/// Builds all five on one rig with the real Patch API (boxes, copies, `Patch::link`).
pub fn build_all(f: &mut Fx) -> Vec<Built> {
    f.patches.clear();
    let mut out = Vec::new();
    for (i, s) in specs().into_iter().enumerate() {
        f.patches.push(Patch::new(s.name));
        let mut map: HashMap<&str, String> = HashMap::new();
        for bx in &s.boxes {
            if bx.copy {
                let name = next_name(&f.patches, i, &f.host.installed, bx.base).unwrap_or_else(|e| panic!("{}: {e}", bx.base));
                f.patches[i].add_copy(bx.base, &name, bx.x, bx.y, Vec::new());
                map.insert(bx.base, name);
            } else {
                f.patches[i].add_at(bx.base, bx.x, bx.y);
                map.insert(bx.base, bx.base.to_string());
            }
        }
        let rep = f.sync(i);
        assert!(rep.errors.is_empty(), "{}: {:?}", s.name, rep.errors);
        let mut settings = Vec::new();
        let mut kept: Vec<(String, Vec<Param>)> = Vec::new();
        for bx in s.boxes.iter().filter(|b| b.copy || !b.sets.is_empty()) {
            let name = map[bx.base].clone();
            let ai = f.index(&name);
            let app = &mut f.apps[ai].1;
            app.on_enter();
            app.on_exit();
            for (label, want) in bx.sets {
                let n = match want {
                    N(n) => Some(*n),
                    T(w) => find_norm(&mut **app, label, w),
                };
                match n {
                    Some(n) => {
                        app.restore_params(&[Param { label: (*label).into(), value: String::new(), norm: Some(n) }]);
                        let shown = app.instance_params().into_iter().find(|p| p.label == *label);
                        if !bx.copy {
                            if let Some(p) = shown.clone() {
                                match kept.iter_mut().find(|(k, _)| *k == name) {
                                    Some((_, v)) => v.push(p),
                                    None => kept.push((name.clone(), vec![p])),
                                }
                            }
                        }
                        match shown.map(|p| p.value) {
                            Some(v) => settings.push(format!("{name}: {label} = {v}")),
                            None => settings.push(format!("{name}: {label} NOT FOUND")),
                        }
                    }
                    None => settings.push(format!("{name}: {label} NOT FOUND ({})", match want { T(w) => *w, N(_) => "" })),
                }
            }
        }
        let names: Vec<String> = map.values().cloned().collect();
        f.host.capture(&mut f.patches[i], &f.apps, &names);
        for (name, ps) in kept {
            if let Some(b) = f.patches[i].boxes.iter_mut().find(|b| b.app == name && b.copy_of.is_none()) {
                b.params = ps;
            }
        }
        let mut p = f.patches[i].clone();
        for (a, c) in &s.notes {
            p.link(Link::Notes { from: resolve(&map, a), to: resolve(&map, c) }, &mut f.apps, &f.roles, &f.w).unwrap_or_else(|e| panic!("{}: notes {a}>{c}: {e}", s.name));
        }
        for (a, c, port) in &s.audio {
            p.link(Link::Audio { from: resolve(&map, a), to: resolve(&map, c), port: *port, out: 0 }, &mut f.apps, &f.roles, &f.w).unwrap_or_else(|e| panic!("{}: audio {a}>{c}: {e}", s.name));
        }
        for (src, tgt, depth, invert) in &s.mods {
            p.link(Link::Mod { source: resolve(&map, src), target: resolve(&map, tgt), depth: *depth, lane: 0, invert: *invert }, &mut f.apps, &f.roles, &f.w).unwrap_or_else(|e| panic!("{}: mod {src}>{tgt}: {e}", s.name));
        }
        for c in &s.cut {
            let name = resolve(&map, c);
            p.set_in_mixer(&name, false, &mut f.apps, &f.w);
        }
        p.sanitize();
        let cables = p.links.len();
        f.patches[i] = p.clone();
        out.push(Built { patch: p, settings, cables });
    }
    out
}

pub fn asset_dir() -> std::path::PathBuf {
    std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/factory_patches")).to_path_buf()
}

pub fn json_of(p: &Patch) -> String {
    let mut s = serde_json::to_string_pretty(p).unwrap();
    s.push('\n');
    s
}

#[test]
#[ignore]
fn regenerate() {
    let mut f = fx(&[]);
    let built = build_all(&mut f);
    std::fs::create_dir_all(asset_dir()).unwrap();
    for (s, b) in specs().iter().zip(&built) {
        std::fs::write(asset_dir().join(format!("{}.json", s.id)), json_of(&b.patch)).unwrap();
        eprintln!("== {} ({} boxes, {} cables)", s.name, b.patch.boxes.len(), b.cables);
        for l in &b.settings {
            eprintln!("   {l}");
        }
    }
}

#[test]
#[ignore]
fn dump_params() {
    let mut f = fx(&[]);
    for app in ["Pam's Workout", "Turing Machine", "Chance", "Scale Snap", "Marbles"] {
        let i = f.index(app);
        f.apps[i].1.on_enter();
        f.apps[i].1.on_exit();
        let ps: Vec<String> = f.apps[i].1.instance_params().into_iter().map(|p| format!("{}={}", p.label, p.value)).collect();
        eprintln!("PARAMS {app}: {}", ps.join(" | "));
    }
}

#[test]
#[ignore]
fn dump_options() {
    let mut f = fx(&[]);
    for (app, label) in [("Plaits", "Engine"), ("Braids", "Shape"), ("Warps", "Algorithm"), ("Clouds", "Mode"), ("Peaks", "A Function"), ("Stages", "Preset"), ("Streams", "A Function")] {
        let i = f.index(app);
        f.apps[i].1.on_enter();
        f.apps[i].1.on_exit();
        let mut seen: Vec<String> = Vec::new();
        for k in 0..=400 {
            f.apps[i].1.restore_params(&[Param { label: label.into(), value: String::new(), norm: Some(k as f32 / 400.0) }]);
            if let Some(p) = f.apps[i].1.instance_params().into_iter().find(|p| p.label == label) {
                if seen.last() != Some(&p.value) && !p.value.contains("->") {
                    seen.push(p.value);
                }
            }
        }
        eprintln!("OPTIONS {app} {label}: {}", seen.join(" | "));
    }
}

// ---- tests of the bundled files ----

use crate::app::Input;
use crate::instances::{number_of, MAX_PER_APP, MAX_TOTAL};
use crate::instances::tests::TURN;
use crate::patch::{seed_factory, PatchBook, FACTORY, FACTORY_MARK, MAX_BOXES, MAX_FILE, MAX_LINKS, MAX_PARAMS, NAME_MAX};

fn bundled() -> Vec<Patch> {
    FACTORY.iter().map(|(id, text)| {
        let mut p: Patch = serde_json::from_str(text).unwrap_or_else(|e| panic!("{id}: {e}"));
        p.sanitize();
        p
    }).collect()
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn the_bundled_files_are_what_the_generator_builds() {
    let _t = lock();
    let mut f = fx(&[]);
    let built = build_all(&mut f);
    for ((id, text), b) in FACTORY.iter().zip(&built) {
        assert_eq!(json_of(&b.patch), *text, "{id}.json is stale: run factory_patches::regenerate");
    }
}

#[test]
fn every_bundled_patch_is_within_the_caps_and_names_only_real_apps_and_ports() {
    let _t = lock();
    let f = fx(&[]);
    let ps = bundled();
    assert_eq!(ps.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["Garden", "Acid Line", "Beat Factory", "Drift Cathedral", "Orch Shredder"]);
    let mut names = std::collections::HashSet::new();
    for ((id, text), p) in FACTORY.iter().zip(&ps) {
        assert!(p.name.chars().count() <= NAME_MAX, "{id}");
        assert!(text.len() as u64 <= MAX_FILE);
        assert!(p.boxes.len() <= MAX_BOXES && p.links.len() <= MAX_LINKS, "{id}");
        assert!(!p.is_old_sample(), "{id} would be hidden as an old sample");
        assert!(p.links.iter().filter(|l| matches!(l, Link::Mod { .. })).count() <= 64, "{id}: more mod cables than CV Tools has lanes");
        assert!(p.instances().len() <= MAX_TOTAL);
        for b in &p.boxes {
            assert!(b.x.is_finite() && b.y.is_finite() && b.params.len() <= MAX_PARAMS, "{id}: {}", b.app);
            assert!(names.insert(b.app.clone()) || b.copy_of.is_none(), "{id}: copy name {} is used twice", b.app);
            match &b.copy_of {
                None => assert!(f.host.installed(&b.app).is_some() || f.roles.manifests.iter().any(|m| m.name == b.app), "{id}: {} is not an installed app", b.app),
                Some(base) => {
                    let bm = f.host.installed(base).unwrap_or_else(|| panic!("{id}: {base} is not installed"));
                    assert!(crate::instances::copyable(bm), "{id}: {base} cannot be copied");
                    assert!(number_of(base, &b.app).is_some(), "{id}: {} is not a copy of {base}", b.app);
                    assert!(p.instances().iter().filter(|(_, x)| x == base).count() <= MAX_PER_APP);
                }
            }
        }
        for l in &p.links {
            assert!(p.has(&l.from_app()) && p.has(&l.to_app()), "{id}: a cable names an app that is not on the map: {l:?}");
        }
    }
}

/// Opens the five like the shell: every patch is applied at load (copies wait), then each is opened in turn.
fn open_all(f: &mut Fx, ps: Vec<Patch>) {
    f.patches = ps;
    for i in 0..f.patches.len() {
        let before = f.patches[i].links.len();
        let problems = f.patches[i].apply(&mut f.apps, &f.roles, &f.w);
        assert!(problems.is_empty(), "{}: {problems:?}", f.patches[i].name);
        assert_eq!(f.patches[i].links.len(), before, "{}: apply dropped a cable", f.patches[i].name);
    }
}

#[test]
fn every_cable_of_every_bundled_patch_resolves_when_the_patch_is_opened() {
    let _t = lock();
    let mut f = fx(&[]);
    let ps = bundled();
    let counts: Vec<usize> = ps.iter().map(|p| p.links.len()).collect();
    open_all(&mut f, ps);
    for i in 0..counts.len() {
        let rep = f.sync(i);
        assert!(rep.errors.is_empty(), "{}: {:?}", f.patches[i].name, rep.errors);
        let p = &f.patches[i];
        assert_eq!(p.links.len(), counts[i], "{}: a cable was lost on opening", p.name);
        for b in p.boxes.iter().filter(|b| b.copy_of.is_some()) {
            assert!(f.apps.iter().any(|(n, _)| *n == b.app), "{}: {} was not built", p.name, b.app);
        }
        for l in &p.links {
            match l {
                Link::Mod { source, target, .. } => {
                    let t = f.w.modbus.index_of(target).unwrap_or_else(|| panic!("{}: {target} is not a dial", p.name));
                    assert!(f.w.modbus.source_index(source).is_some(), "{}: {source} is not a source", p.name);
                    assert!(f.w.modbus.sources_of_target(t).contains(source), "{}: {source} is not bound to {target}", p.name);
                }
                Link::Notes { from, to } => assert!(f.w.notes.instrument_index(to).is_some() && f.apps.iter().any(|(n, _)| n == from), "{}: {from} > {to}", p.name),
                Link::Audio { from, to, .. } => assert!(crate::rig::audio_index(&f.w.audio, from).is_some() && f.apps.iter().any(|(n, _)| n == to), "{}: {from} > {to}", p.name),
            }
        }
    }
}

#[test]
fn a_few_seconds_of_every_bundled_patch_is_finite_and_the_report_says_what_sounds() {
    let _t = lock();
    let mut f = fx(&[]);
    let ps = bundled();
    let names: Vec<String> = ps.iter().map(|p| p.name.clone()).collect();
    open_all(&mut f, ps);
    for i in 0..names.len() {
        let rep = f.sync(i);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        let boxes: Vec<String> = f.patches[i].boxes.iter().map(|b| b.app.clone()).collect();
        // The shell builds an app the first time it is shown; a stopped transport is left stopped.
        for n in &boxes {
            let ai = f.index(n);
            f.apps[ai].1.on_enter();
            f.apps[ai].1.on_exit();
        }
        let (mut energy, mut bad) = (0.0f32, 0usize);
        let mods: Vec<(String, usize)> = f.patches[i].links.iter().filter_map(|l| match l { Link::Mod { source, target, .. } => f.w.modbus.index_of(target).map(|t| (format!("{source} > {target}"), t)), _ => None }).collect();
        let mut peaks = vec![0.0f32; mods.len()];
        for _ in 0..600 {
            for n in &boxes {
                let ai = f.index(n);
                f.apps[ai].1.tick(&Input::default());
            }
            let (e, b) = f.render(1);
            energy += e;
            bad += b;
            for (k, (_, t)) in mods.iter().enumerate() {
                if let Some(v) = f.w.modbus.peek(*t) {
                    peaks[k] = peaks[k].max(v.abs());
                }
            }
        }
        for ((label, _), pk) in mods.iter().zip(&peaks) {
            eprintln!("   CABLE {label}: peak {pk:.3}");
        }
        for n in &boxes {
            if let Some(idx) = crate::rig::audio_index(&f.w.audio, n) {
                let _ = idx;
                eprintln!("   AUDIO {n}: last block {:.4}", f.bus_energy(n));
            }
        }
        eprintln!("RENDER {}: energy {energy:.3}, non-finite {bad}", names[i]);
        assert_eq!(bad, 0, "{}: non-finite samples", names[i]);
        assert!(energy.is_finite());
        // Orch Shredder chops a clip loaded in Slicer from the SD card; none is bundled, so it is silent until one is.
        if names[i] != "Orch Shredder" {
            assert!(energy > 0.0, "{} made no sound in 3 seconds on its own", names[i]);
        }
    }
}

/// docs/AUDIO_PATHS.md section 7: the source-muting default (a processor's Source row closes the source's direct Mixer
/// output) does not touch a bundled patch. Patches carry only cables; a cabled source is governed by the patch's own dry
/// send (`mixer_cut`) exactly as before, so it is audible when the patch lets it be and silent when the patch cut it, and
/// no bundled patch stores a Source / Carrier / Modulator row that could close a path unseen.
#[test]
fn the_source_muting_default_leaves_every_bundled_patch_sounding_as_designed() {
    let _t = lock();
    let mut f = fx(&[]);
    let ps = bundled();
    for p in &ps {
        for b in &p.boxes {
            for prm in &b.params {
                let l = prm.label.to_lowercase();
                assert!(!(l.contains("source") || l.contains("carrier") || l.contains("modulator")) || prm.value.eq_ignore_ascii_case("none") || prm.value.eq_ignore_ascii_case("off"),
                    "{}: {} stores the processor input row {:?} = {:?}; it would now close that source's direct output", p.name, b.app, prm.label, prm.value);
            }
        }
    }
    open_all(&mut f, ps);
    for i in 0..f.patches.len() {
        let rep = f.sync(i);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        let boxes: Vec<String> = f.patches[i].boxes.iter().map(|b| b.app.clone()).collect();
        for n in &boxes {
            let ai = f.index(n);
            f.apps[ai].1.on_enter();
            f.apps[ai].1.on_exit();
        }
        for _ in 0..120 {
            for n in &boxes {
                let ai = f.index(n);
                f.apps[ai].1.tick(&Input::default());
            }
            f.render(1);
        }
        let p = &f.patches[i];
        for l in &p.links {
            let Link::Audio { from, to, .. } = l else { continue };
            let g = crate::rig::source_gate(&f.w.audio, from).unwrap_or_else(|| panic!("{}: {from} has no bus source", p.name));
            // The cable closes the source's dry send (docs/PATCH_MANUAL.md section 5), long before the Source-row rule: the
            // source is heard through the effect only, and no bundled patch opens the send. So its sound is the effect's.
            assert!(g.feeds() > 0, "{}: the cable {from} > {to} is not counted as a feed", p.name);
            assert!(!g.direct_audible() && g.dry() == 0.0, "{}: {from} (cabled into {to}) is in the Mixer beside the effect, which the patch never asked for", p.name);
            assert!(!g.output_silenced(), "{}: {from} is silenced by a HEAR = Dry it never chose", p.name);
            let sink = crate::rig::source_gate(&f.w.audio, to);
            assert!(sink.is_none_or(|s| !s.output_silenced()), "{}: {to}, the effect the cable ends in, is itself out of the Mixer", p.name);
        }
    }
}

/// "Warps 2" is the copy of "Warps": the app it was made from.
fn base_name(n: &str) -> String {
    match n.rsplit_once(' ') {
        Some((b, d)) if d.chars().all(|c| c.is_ascii_digit()) && !d.is_empty() => b.to_string(),
        _ => n.to_string(),
    }
}

#[test]
fn acid_line_runs_warps_through_the_filter_into_the_clouds_delay() {
    let _t = lock();
    let mut f = fx(&[]);
    let ps = bundled();
    let acid = ps.iter().position(|p| p.name == "Acid Line").unwrap();
    let audio: Vec<(String, String)> = ps[acid].links.iter().filter_map(|l| match l { Link::Audio { from, to, .. } => Some((base_name(from), base_name(to))), _ => None }).collect();
    assert_eq!(audio, vec![("Braids".into(), "Warps".into()), ("Warps".into(), "Vector Filter".into()), ("Vector Filter".into(), "Clouds".into())], "the delay comes after the filter");
    open_all(&mut f, ps);
    let rep = f.sync(acid);
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    let boxes: Vec<String> = f.patches[acid].boxes.iter().map(|b| b.app.clone()).collect();
    for n in &boxes {
        let ai = f.index(n);
        f.apps[ai].1.on_enter();
        f.apps[ai].1.on_exit();
    }
    let (mut filter, mut delay) = (0.0f32, 0.0f32);
    let find = |base: &str| boxes.iter().find(|b| base_name(b) == base).unwrap().clone();
    let (vf, cl) = (find("Vector Filter"), find("Clouds"));
    for _ in 0..600 {
        for n in &boxes {
            let ai = f.index(n);
            f.apps[ai].1.tick(&Input::default());
        }
        f.render(1);
        filter = filter.max(f.bus_energy(&vf));
        delay = delay.max(f.bus_energy(&cl));
    }
    assert!(filter > 0.0, "the filter passes audio on the bus although an insert muted its mixer strip");
    assert!(delay > 0.0, "and Clouds hears it: {delay}");
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("portamax-factory-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn the_bundled_patches_are_written_once_as_ordinary_files_and_stay_deleted() {
    let dir = scratch("seed");
    assert_eq!(seed_factory(&dir), 5);
    let mut book = PatchBook::load_from(&dir);
    let mut names: Vec<_> = book.patches.iter().map(|p| p.name.clone()).collect();
    names.sort();
    assert_eq!(names, vec!["Acid Line", "Beat Factory", "Drift Cathedral", "Garden", "Orch Shredder"]);
    assert!(book.patches.iter().all(|p| p.path.is_some()));
    // Starting again writes nothing.
    assert_eq!(seed_factory(&dir), 0);
    assert_eq!(PatchBook::load_from(&dir).patches.len(), 5);
    // Deleted means deleted, even after a restart.
    let i = book.patches.iter().position(|p| p.name == "Garden").unwrap();
    book.delete(i);
    assert_eq!(seed_factory(&dir), 0);
    assert_eq!(PatchBook::load_from(&dir).patches.len(), 4);
    assert!(!PatchBook::load_from(&dir).patches.iter().any(|p| p.name == "Garden"));
    // Edits are the user's: a renamed, moved patch is not put back.
    let mut book = PatchBook::load_from(&dir);
    let j = book.patches.iter().position(|p| p.name == "Acid Line").unwrap();
    book.patches[j].name = "My acid".into();
    book.patches[j].move_box("Braids 2", 1.0, 2.0);
    book.save(j).ok();
    let _ = book.save_in(j, &dir);
    assert_eq!(seed_factory(&dir), 0);
    let again = PatchBook::load_from(&dir);
    assert!(again.patches.iter().any(|p| p.name == "My acid") && !again.patches.iter().any(|p| p.name == "Acid Line"));
    assert!(std::fs::read_to_string(dir.join(FACTORY_MARK)).unwrap().lines().count() == 5);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_patch_of_the_same_name_or_file_is_never_overwritten_by_the_bundled_one() {
    let dir = scratch("keep");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("garden.json"), r#"{"name":"Garden","boxes":[{"app":"Plaits","x":1.0,"y":2.0}],"links":[]}"#).unwrap();
    assert_eq!(seed_factory(&dir), 5);
    let mine = std::fs::read_to_string(dir.join("garden.json")).unwrap();
    assert!(mine.contains("\"Plaits\"") && !mine.contains("Marbles"), "the user's file is untouched");
    assert!(dir.join("garden-2.json").exists());
    let _ = std::fs::remove_dir_all(dir);
}

/// Puts the bundled patches into the real `saves/patches` now, without starting the app (the app does the
/// same on its next start; this is a no-op for ids already recorded).
#[test]
#[ignore]
fn seed_the_real_saves_folder() {
    let n = seed_factory(&crate::patch::saves_dir());
    eprintln!("SEEDED {n}");
}
