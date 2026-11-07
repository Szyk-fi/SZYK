//! Stress tests for the PATCH feature, end to end: the Patch model, the rig, the
//! map's pure layer (`patch_map`), ModBus stacked modulation, persistence and the
//! audio-thread contract. Everything here uses real apps from `apps/` and scratch
//! directories (never `saves/` or `sd/`). Test-only module.

use crate::app::App;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::{ModBus, MAX_STACK};
use crate::note_bus::NoteBus;
use crate::patch::{release_link, Link, Patch, PatchBook};
use crate::patch_map as pm;
use crate::registry::manifest_contract_tests::test_context;
use crate::registry::Registry;
use crate::rig::{Roles, Wiring};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % (n.max(1) as u64)) as usize
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
    /// Mostly sane numbers, sometimes the ones that break arithmetic.
    pub fn nasty(&mut self) -> f32 {
        const W: [f32; 14] = [0.0, -0.0, 1.0, -1.0, 1e9, -1e9, f32::MAX, f32::MIN, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MIN_POSITIVE, 20_000.0, 20_001.0];
        if self.chance(0.5) { W[self.below(W.len())] } else { (self.f() - 0.5) * 3000.0 }
    }
}

pub struct Rig {
    pub apps: Vec<(String, Box<dyn App>)>,
    pub roles: Roles,
    pub w: Wiring,
    pub ports: HashMap<String, pm::Ports>,
    /// The player's hands the Pads node reads (what the shell publishes each frame).
    pub player: Arc<crate::player_bus::PlayerBus>,
    /// Declared last so it is dropped last: while any O&C firmware may be loaded, no other test runs one.
    _oc: Option<std::sync::MutexGuard<'static, ()>>,
    /// A rig of every app drives their global state too (the Yarns firmware's Latch / Run): it takes the same turn as the
    /// other all-app walks (`instances::tests::TURN`), so none of them sees a setting changed under it.
    _all: Option<std::sync::MutexGuard<'static, ()>>,
}

impl Rig {
    /// A rig of the named app ids (plus CV Tools), or of every installed app except O&C (which
    /// runs real firmware, one per process: it has its own test below).
    pub fn new(only: Option<&[&str]>) -> Rig {
        let all = only.is_none().then(|| crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner()));
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| only.map_or(m.id != "oc", |o| o.contains(&m.id.as_str()) || m.id == "cv_tools")).collect();
        let oc = manifests.iter().any(|m| m.id == "oc").then(|| crate::apps::oc::tests::LOCK.lock().unwrap_or_else(|e| e.into_inner()));
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let w = Wiring { notes: ctx.get::<NoteBus>(), audio: ctx.get::<AudioBus>(), mixer: ctx.get::<MixerBus>(), modbus };
        let player = ctx.get::<crate::player_bus::PlayerBus>();
        let registry = Registry::new(ctx);
        let apps = registry.build(&manifests);
        let ports = pm::port_book(&manifests);
        Rig { apps, roles: Roles::new(manifests), w, ports, player, _oc: oc, _all: all }
    }
    pub fn names(&self) -> Vec<String> {
        self.apps.iter().map(|(n, _)| n.clone()).collect()
    }
}

/// The shell's `plug`: notes and audio have one feeder per target.
pub fn plug(p: &mut Patch, link: Link, rig: &mut Rig) -> Result<(), String> {
    if !matches!(link, Link::Mod { .. }) {
        let old: Vec<usize> = p.links.iter().enumerate().filter(|(_, l)| l.kind_name() == link.kind_name() && l.to_app() == link.to_app() && match (l, &link) { (Link::Audio { port: a, .. }, Link::Audio { port: b, .. }) => a == b, _ => true }).map(|(i, _)| i).collect();
        for i in old.into_iter().rev() {
            p.unlink(i, &mut rig.apps, &rig.w);
        }
    }
    p.link(link, &mut rig.apps, &rig.roles, &rig.w)
}

/// A link the map could offer between two boxes of the patch (possibly the same box).
pub fn random_link(rig: &Rig, p: &Patch, rng: &mut Rng) -> Option<Link> {
    if p.boxes.is_empty() {
        return None;
    }
    let kind = rng.below(3);
    let k = [pm::Kind::Audio, pm::Kind::Notes, pm::Kind::Mod][kind];
    let outs: Vec<&String> = p.boxes.iter().map(|b| &b.app).filter(|a| rig.ports[*a].has_out(k)).collect();
    let ins: Vec<&String> = p.boxes.iter().map(|b| &b.app).filter(|a| rig.ports[*a].has_in(k)).collect();
    if outs.is_empty() || ins.is_empty() {
        return None;
    }
    let a = outs[rng.below(outs.len())].clone();
    let b = if rng.chance(0.05) && ins.contains(&&a) { a.clone() } else { ins[rng.below(ins.len())].clone() };
    match pm::plan(&rig.ports, kind, &a, &b).ok()? {
        pm::Plan::Link(l) => Some(l),
        pm::Plan::Dials { source, targets } => Some(pm::mod_link(&source, &targets[rng.below(targets.len())])),
        pm::Plan::Inputs { src, dst, names } => Some(Link::Audio { from: src, to: dst, port: rng.below(names.len()), out: 0 }),
        pm::Plan::AudioOuts { src, dst, outs, ins } => Some(Link::Audio { from: src, to: dst, port: if ins.is_empty() { 0 } else { rng.below(ins.len()) }, out: rng.below(outs.len()) }),
        pm::Plan::Outputs { sources } => {
            let t = &rig.ports[&b].mod_in;
            Some(pm::mod_link(&sources[rng.below(sources.len())], &t[rng.below(t.len())]))
        }
    }
}

/// The invariants of one patch that is the only active one on the rig.
pub fn check(rig: &Rig, p: &Patch) -> Result<(), String> {
    let mut seen = HashSet::new();
    for b in &p.boxes {
        if !seen.insert(b.app.clone()) {
            return Err(format!("duplicate box {}", b.app));
        }
        if !(b.x.is_finite() && b.y.is_finite()) {
            return Err(format!("box {} not finite: {} {}", b.app, b.x, b.y));
        }
        if b.x.abs() > pm::WORLD_LIMIT || b.y.abs() > pm::WORLD_LIMIT {
            return Err(format!("box {} outside the world: {} {}", b.app, b.x, b.y));
        }
    }
    let mut lanes = HashSet::new();
    let mut per_target: HashMap<&str, usize> = HashMap::new();
    let mut notes_from: HashSet<&str> = HashSet::new();
    let mut audio_to: HashSet<(&String, usize)> = HashSet::new();
    for (i, l) in p.links.iter().enumerate() {
        if !seen.contains(&l.from_app()) || !seen.contains(&l.to_app()) {
            return Err(format!("dangling link {i}: {l:?}"));
        }
        if p.links[..i].iter().any(|o| match (o, l) {
            (Link::Mod { source: a, target: b, .. }, Link::Mod { source: c, target: d, .. }) => a == c && b == d,
            _ => o == l,
        }) {
            return Err(format!("duplicate link {l:?}"));
        }
        match l {
            Link::Mod { target, depth, lane, .. } => {
                if !depth.is_finite() || !(0.0..=1.0).contains(depth) {
                    return Err(format!("depth out of range: {l:?}"));
                }
                if !lanes.insert(*lane) {
                    return Err(format!("two cables share CV lane {lane}"));
                }
                *per_target.entry(target).or_default() += 1;
                let t = rig.w.modbus.index_of(target).ok_or_else(|| format!("{target} unknown"))?;
                let Link::Mod { source, .. } = l else { unreachable!() };
                if !rig.w.modbus.sources_of_target(t).contains(source) {
                    return Err(format!("{source} -> {target} is recorded but not bound"));
                }
            }
            Link::Notes { from, to } => {
                let pads = from == crate::apps::pads::NAME;
                // Pads fans out: its first cable is the route, the others are in its fan.
                if !notes_from.insert(from) && !pads {
                    return Err(format!("{from} has two note cables but one route"));
                }
                let slot = rig.w.notes.instrument_index(to).ok_or("no slot")?;
                if pads {
                    let route = rig.w.notes.sources().into_iter().find(|(n, _, _)| n == from).map(|(_, _, r)| r.load(std::sync::atomic::Ordering::Relaxed));
                    if route != Some(slot) && !rig.w.notes.fan_of(from).is_some_and(|f| f.has(slot)) {
                        return Err(format!("{from} -> {to}: neither the route nor the fan has slot {slot}"));
                    }
                    continue;
                }
                for (name, _o, route) in rig.w.notes.sources() {
                    if name == *from || name.starts_with(&format!("{from} ")) {
                        let r = route.load(std::sync::atomic::Ordering::Relaxed);
                        if r != slot {
                            return Err(format!("{from} -> {to}: route is {r}, slot {slot}"));
                        }
                    }
                }
            }
            Link::Audio { to, port, .. } => {
                if !audio_to.insert((to, *port)) {
                    return Err(format!("{to} has two audio feeders but one input"));
                }
            }
        }
    }
    if let Some((t, n)) = per_target.iter().find(|(_, n)| **n > MAX_STACK) {
        return Err(format!("{t} stacks {n} > {MAX_STACK}"));
    }
    // No leaked bindings: every bound pair on the bus is a cable of this patch.
    let mods = p.links.iter().filter(|l| matches!(l, Link::Mod { .. })).count();
    let bound: usize = (0..rig.w.modbus.len()).map(|t| rig.w.modbus.sources_of_target(t).len()).sum();
    if bound != mods {
        return Err(format!("{bound} bindings on the bus for {mods} mod cables"));
    }
    // The pure layer agrees with the model.
    let cab = pm::bundle(pm::cables(p));
    let in_bundles: usize = cab.iter().map(|c| c.links.len()).sum();
    if in_bundles != p.links.len() {
        return Err(format!("{} links but {in_bundles} in bundles", p.links.len()));
    }
    if cab.iter().flat_map(|c| c.links.iter()).any(|i| *i >= p.links.len()) {
        return Err("bundle names a link that does not exist".into());
    }
    let s = pm::scene(p, &rig.ports, &cab);
    if s.boxes.len() != p.boxes.len() {
        return Err("scene boxes".into());
    }
    for b in &p.boxes {
        let ports = &rig.ports[&b.app];
        let rows = pm::zoom_rows(&b.app, ports, p);
        for r in &rows {
            if r.links.iter().any(|i| *i >= p.links.len()) {
                return Err(format!("zoom row {} names a missing link", r.label));
            }
        }
    }
    // Round trip through JSON is identical.
    let text = serde_json::to_string(p).map_err(|e| e.to_string())?;
    let back: Patch = serde_json::from_str(&text).map_err(|e| format!("own output does not load: {e}"))?;
    if back.boxes != p.boxes || back.links != p.links || back.name != p.name || back.pads_cut != p.pads_cut || back.mixer_cut != p.mixer_cut {
        return Err("json roundtrip differs".into());
    }
    Ok(())
}

fn scratch(tag: &str) -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("portamax-stress-{tag}-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// One random edit, the way the shell makes it. Returns a tag for failure messages.
pub fn step(rig: &mut Rig, p: &mut Patch, rng: &mut Rng, errs: &mut HashMap<String, usize>) -> String {
    let all = rig.names();
    let op = rng.below(100);
    match op {
        0..=14 => {
            let a = all[rng.below(all.len())].clone();
            let (x, y) = pm::free_spot(p, rng.nasty().clamp(-3000.0, 3000.0), rng.nasty().clamp(-3000.0, 3000.0));
            if rng.chance(0.5) { p.add(&a) } else { p.add_at(&a, x, y) }
            format!("add {a}")
        }
        15..=64 => match random_link(rig, p, rng) {
            Some(l) => {
                let tag = format!("link {l:?}");
                let kind = l.kind_name();
                match plug(p, l, rig) {
                    Err(e) => *errs.entry(e.chars().take(40).collect()).or_default() += 1,
                    Ok(()) => *errs.entry(format!("OK {kind}")).or_default() += 1,
                }
                tag
            }
            None => "link none".into(),
        },
        65..=70 => {
            if p.links.is_empty() { return "unlink none".into(); }
            let i = rng.below(p.links.len());
            p.unlink(i, &mut rig.apps, &rig.w);
            format!("unlink {i}")
        }
        71..=78 => {
            let mods: Vec<usize> = p.links.iter().enumerate().filter(|(_, l)| matches!(l, Link::Mod { .. })).map(|(i, _)| i).collect();
            if mods.is_empty() { return "setmod none".into(); }
            let i = mods[rng.below(mods.len())];
            let (d, inv) = (rng.nasty(), rng.chance(0.5));
            let _ = p.set_mod(i, d, inv, &mut rig.apps, &rig.w);
            format!("set_mod {i} {d} {inv}")
        }
        79..=80 => {
            if p.boxes.is_empty() { return "remove none".into(); }
            let a = p.boxes[rng.below(p.boxes.len())].app.clone();
            let gone = p.remove(&a);
            for l in &gone { release_link(l, &p.links, &mut rig.apps, &rig.w); }
            format!("remove {a}")
        }
        81..=82 => {
            p.cut_default_notes(&rig.w);
            "cut pads".into()
        }
        83..=87 => {
            if p.boxes.is_empty() { return "mixer none".into(); }
            let a = p.boxes[rng.below(p.boxes.len())].app.clone();
            let on = rng.chance(0.5);
            p.set_in_mixer(&a, on, &mut rig.apps, &rig.w);
            format!("mixer {a} {on}")
        }
        88..=94 => {
            if p.boxes.is_empty() { return "move none".into(); }
            let a = p.boxes[rng.below(p.boxes.len())].app.clone();
            let (x, y) = (rng.nasty(), rng.nasty());
            p.move_box(&a, x, y);
            format!("move {a} {x} {y}")
        }
        95..=98 => {
            // Save, load, and re-open the patch: release everything, load from disk, apply.
            let dir = scratch("roundtrip");
            let mut book = PatchBook { patches: vec![p.clone()] };
            book.patches[0].path = None;
            book.save_in(0, &dir).expect("save");
            let loaded = PatchBook::load_from(&dir);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(loaded.patches.len(), 1, "the saved patch loads back");
            let mut q = loaded.patches.into_iter().next().unwrap();
            assert_eq!((&q.boxes, &q.links, &q.name, q.pads_cut, &q.mixer_cut), (&p.boxes, &p.links, &p.name, p.pads_cut, &p.mixer_cut), "save -> load identical");
            for l in p.links.clone().iter().rev() { release_link(l, &[], &mut rig.apps, &rig.w); }
            let problems = q.apply(&mut rig.apps, &rig.roles, &rig.w);
            for pr in problems { *errs.entry(format!("apply: {}", &pr.chars().take(40).collect::<String>())).or_default() += 1; }
            q.path = None;
            *p = q;
            "reload".into()
        }
        _ => {
            // Fill the map: add a handful of apps.
            for _ in 0..4 { let a = all[rng.below(all.len())].clone(); p.add(&a); }
            "burst add".into()
        }
    }
}

#[test]
fn random_edits_on_every_app_keep_every_invariant() {
    let mut rig = Rig::new(None);
    let n_apps = rig.apps.len();
    assert!(n_apps >= 50, "the whole catalogue is installed, got {n_apps}");
    let seeds: usize = std::env::var("STRESS_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
    let ops: usize = std::env::var("STRESS_OPS").ok().and_then(|s| s.parse().ok()).unwrap_or(1500);
    let mut errs = HashMap::new();
    let t0 = std::time::Instant::now();
    let mut total = 0;
    let mut max_links = 0;
    for seed in 0..seeds as u64 {
        let mut rng = Rng(0xC0FFEE + seed);
        let mut p = Patch::new(&format!("Stress {seed}"));
        let mut log: Vec<String> = Vec::new();
        for i in 0..ops {
            let tag = step(&mut rig, &mut p, &mut rng, &mut errs);
            log.push(tag);
            total += 1;
            max_links = max_links.max(p.links.len());
            if let Err(e) = check(&rig, &p) {
                let tail = log[log.len().saturating_sub(8)..].join("\n  ");
                panic!("seed {seed} op {i}: {e}\n  last ops:\n  {tail}");
            }
        }
        // Everything off again: the buses are clean.
        for i in (0..p.links.len()).rev() { p.unlink(i, &mut rig.apps, &rig.w); }
        let bound: usize = (0..rig.w.modbus.len()).map(|t| rig.w.modbus.sources_of_target(t).len()).sum();
        assert_eq!(bound, 0, "seed {seed}: bindings left after unlinking everything");
    }
    let mut e: Vec<_> = errs.into_iter().collect();
    e.sort_by_key(|x| std::cmp::Reverse(x.1));
    eprintln!("STRESS {n_apps} apps, {total} ops in {:?}, up to {max_links} cables at once; outcomes: {e:?}", t0.elapsed());
}

// ---------------------------------------------------------------------------
// Persistence abuse
// ---------------------------------------------------------------------------

fn sample_patch() -> Patch {
    let mut p = Patch::new("Sample");
    for a in ["Marbles", "Plaits", "Clouds", "CV Tools", "Pads"] {
        p.add(a);
    }
    p.links.push(Link::Mod { source: "Marbles: X1".into(), target: "Plaits: Harmonics".into(), depth: 0.5, lane: 0, invert: false });
    p.links.push(Link::Mod { source: "Marbles: Y".into(), target: "Plaits: Harmonics".into(), depth: 0.25, lane: 1, invert: true });
    p.links.push(Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 });
    p.links.push(Link::Notes { from: "Pads".into(), to: "Plaits".into() });
    p.mixer_cut.push("Marbles".into());
    p
}

#[test]
fn corrupted_truncated_old_and_hostile_patch_files_never_panic() {
    let good = serde_json::to_string_pretty(&sample_patch()).unwrap();
    let mut rng = Rng(7);
    let mut loaded = 0;
    // Every prefix of a valid file.
    for i in 0..good.len() {
        if !good.is_char_boundary(i) {
            continue;
        }
        if let Ok(mut p) = serde_json::from_str::<Patch>(&good[..i]) {
            p.sanitize();
            loaded += 1;
        }
    }
    // Random byte damage (kept valid UTF-8 by replacing with ASCII).
    let bytes = good.as_bytes().to_vec();
    for _ in 0..20_000 {
        let mut b = bytes.clone();
        for _ in 0..1 + rng.below(4) {
            let at = rng.below(b.len());
            { let t = b" {}[]\",:0123456789-.eEtfnulabcXYZ\\/"; b[at] = t[rng.below(t.len())]; }
        }
        if let Ok(t) = String::from_utf8(b) {
            if let Ok(mut p) = serde_json::from_str::<Patch>(&t) {
                p.sanitize();
                assert!(p.name.chars().count() <= crate::patch::NAME_MAX && !p.name.is_empty());
                assert!(p.boxes.iter().all(|b| b.x.is_finite() && b.y.is_finite()));
                loaded += 1;
            }
        }
    }
    assert!(loaded > 1000, "damage that keeps the file valid still loads");
    // Hostile shapes.
    for text in [
        "".to_string(), "null".into(), "[]".into(), "{}".into(), "\u{feff}{\"name\":\"x\"}".into(),
        "[".repeat(300_000), "{\"a\":".repeat(300_000),
        r#"{"name":"x","boxes":[{"app":"A","x":1e999,"y":0}]}"#.into(),
        r#"{"name":"x","boxes":[{"app":"A","x":"NaN","y":0}]}"#.into(),
        r#"{"name":"x","links":[{"kind":"teleport","from":"a"}]}"#.into(),
        r#"{"name":"x","links":[{"kind":"mod","source":"a","target":"b","depth":null}]}"#.into(),
        r#"{"name":42}"#.into(),
    ] {
        let _ = serde_json::from_str::<Patch>(&text).map(|mut p| p.sanitize());
    }
    // Old format: no mixer_cut, no pads_cut, no invert, no lane.
    let mut old: Patch = serde_json::from_str(r#"{"name":"Old","boxes":[{"app":"Marbles","x":1.0,"y":2.0},{"app":"Plaits","x":3.0,"y":4.0}],"links":[{"kind":"mod","source":"Marbles: X1","target":"Plaits: Harmonics","depth":2.5}]}"#).unwrap();
    old.sanitize();
    assert!(matches!(&old.links[0], Link::Mod { depth, invert: false, lane: 0, .. } if *depth == 1.0), "an old cable loads and its depth is brought into range");
}

#[test]
fn a_hostile_patch_file_is_cleaned_in_linear_time() {
    let mut p = Patch::new("Big");
    for i in 0..5000 {
        p.boxes.push(crate::patch::PBox::plain(&format!("App {}", i % 700), f32::NAN, 1e30));
    }
    for i in 0..60_000 {
        p.links.push(Link::Mod { source: format!("App {}: Out", i % 300), target: format!("App {}: In {}", (i / 7) % 300, i % 3), depth: f32::NAN, lane: i, invert: false });
    }
    let t = std::time::Instant::now();
    p.sanitize();
    let dt = t.elapsed();
    eprintln!("sanitize of 5000 boxes / 60000 cables: {dt:?} -> {} boxes {} cables", p.boxes.len(), p.links.len());
    assert!(dt.as_secs_f32() < 2.0, "took {dt:?}");
    assert!(p.boxes.len() <= crate::patch::MAX_BOXES && p.links.len() <= crate::patch::MAX_LINKS);
    assert!(p.boxes.iter().all(|b| b.x == 0.0 && b.y == 20_000.0));
}

#[test]
fn patch_names_that_collide_or_are_odd_never_overwrite_each_other_or_escape_the_folder() {
    let dir = scratch("names");
    let long = "x".repeat(300);
    let names: Vec<String> = ["Drift!", "Drift?", "drift", "DRIFT", "Drift ", "../../etc/passwd", "a/b", "a\\b", "", "   ", "\u{1F600}\u{1F600}", "\u{540D}\u{524D}", &long, "nul\0", "line\nbreak", "CON", ".hidden", "..", "\u{dc}n\u{ef}", "Mine"]
        .iter().map(|s| s.to_string()).collect();
    let mut book = PatchBook { patches: names.iter().map(|n| Patch::new(n)).collect() };
    for i in 0..book.patches.len() {
        book.patches[i].add("Plaits");
        book.save_in(i, &dir).unwrap_or_else(|e| panic!("saving {:?}: {e}", names[i]));
    }
    let paths: HashSet<_> = book.patches.iter().map(|p| p.path.clone().unwrap()).collect();
    assert_eq!(paths.len(), names.len(), "every patch has its own file");
    assert!(paths.iter().all(|p| p.parent() == Some(dir.as_path())), "no file leaves the saves folder");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), names.len(), "and nothing else is written (no stray temp files)");
    let back = PatchBook::load_from(&dir);
    assert_eq!(back.patches.len(), names.len(), "every one loads back");
    for p in &back.patches {
        assert!(p.name.chars().count() <= 16 && !p.name.is_empty() && !p.name.chars().any(|c| c.is_control()), "{:?}", p.name);
        assert_eq!(p.boxes.len(), 1);
    }
    // Saving again keeps each patch in its own file.
    for i in 0..book.patches.len() {
        book.save_in(i, &dir).unwrap();
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), names.len());
    // Deleting out of range or twice is harmless.
    book.delete(999);
    let n = book.patches.len();
    book.delete(0);
    book.delete(n);
    assert_eq!(book.patches.len(), n - 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_failed_save_reports_an_error_and_leaves_the_old_file_whole() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("diskfull");
    let mut book = PatchBook { patches: vec![sample_patch()] };
    book.save_in(0, &dir).unwrap();
    let path = book.patches[0].path.clone().unwrap();
    let before = std::fs::read_to_string(&path).unwrap();
    // (a) the temp file cannot be created (a directory sits in its place).
    std::fs::create_dir(path.with_extension("json.tmp")).unwrap();
    book.patches[0].add("Braids");
    assert!(book.save_in(0, &dir).is_err(), "no way to write is an error, not a panic");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before, "the old file is untouched");
    std::fs::remove_dir(path.with_extension("json.tmp")).unwrap();
    // (b) the target is a directory.
    let mut q = PatchBook { patches: vec![Patch::new("Q")] };
    q.patches[0].path = Some(dir.join("q.json"));
    std::fs::create_dir(dir.join("q.json")).unwrap();
    assert!(q.save_in(0, &dir).is_err());
    assert!(!dir.join("q.json.tmp").exists(), "no temp file is left behind");
    // (c) a read-only folder.
    let ro = dir.join("ro");
    std::fs::create_dir(&ro).unwrap();
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
    let mut r = PatchBook { patches: vec![Patch::new("R")] };
    let res = r.save_in(0, &ro);
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
    if std::fs::write(ro.join("probe"), "x").is_ok() {
        eprintln!("(running with rights that ignore read-only folders; case c not meaningful)");
    } else {
        assert!(res.is_err());
    }
    // (d) a save that works after the trouble.
    book.save_in(0, &dir).unwrap();
    assert!(PatchBook::load_from(&dir).patches.iter().any(|p| p.name == "Sample" && p.boxes.len() == 6));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn huge_and_non_json_files_in_the_patch_folder_are_skipped() {
    let dir = scratch("huge");
    std::fs::create_dir_all(&dir).unwrap();
    let mut book = PatchBook { patches: vec![sample_patch()] };
    book.save_in(0, &dir).unwrap();
    std::fs::write(dir.join("big.json"), vec![b' '; (crate::patch::MAX_FILE + 10) as usize]).unwrap();
    std::fs::write(dir.join("garbage.json"), [0xff, 0xfe, 0x00, 0x01]).unwrap();
    std::fs::write(dir.join("empty.json"), "").unwrap();
    std::fs::write(dir.join("notes.txt"), "{}").unwrap();
    std::fs::create_dir(dir.join("dir.json")).unwrap();
    let loaded = PatchBook::load_from(&dir);
    assert_eq!(loaded.patches.len(), 1);
    assert!(PatchBook::load_from(&dir.join("does-not-exist")).patches.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn opening_a_patch_with_missing_apps_and_unknown_ports_reports_and_survives() {
    let mut rig = Rig::new(Some(&["plaits", "marbles"]));
    let mut p = Patch::new("Odd");
    for a in ["Plaits", "Marbles", "Ghost App", "CV Tools"] { p.add(a); }
    p.links = vec![
        Link::Mod { source: "Marbles: X1".into(), target: "Plaits: Harmonics".into(), depth: 0.5, lane: 3, invert: false },
        Link::Mod { source: "Marbles: Nope".into(), target: "Plaits: Harmonics".into(), depth: 0.5, lane: 0, invert: false },
        Link::Mod { source: "Marbles: X1".into(), target: "Plaits: Nope".into(), depth: 0.5, lane: 0, invert: false },
        Link::Mod { source: "Ghost App: Out".into(), target: "Plaits: Harmonics".into(), depth: 0.5, lane: 0, invert: false },
        Link::Notes { from: "Ghost App".into(), to: "Plaits".into() },
        Link::Notes { from: "Marbles".into(), to: "Ghost App".into() },
        Link::Audio { from: "Plaits".into(), to: "Ghost App".into(), port: 0, out: 0 },
        Link::Audio { from: "Marbles".into(), to: "Plaits".into(), port: 0, out: 0 },
        Link::Notes { from: "Plaits".into(), to: "Marbles".into() },
    ];
    let problems = p.apply(&mut rig.apps, &rig.roles, &rig.w);
    eprintln!("odd patch problems: {problems:?}");
    assert!(problems.len() >= 5 && problems.iter().any(|s| s.contains("Ghost App is not installed")), "each bad cable is reported: {problems:?}");
    check(&rig, &{ let mut q = p.clone(); q.boxes.retain(|b| b.app != "Ghost App"); q.links.retain(|l| !format!("{l:?}").contains("Ghost App")); q }).expect("what remains is consistent");
}

// ---------------------------------------------------------------------------
// Pointer and view abuse (the map's pure gesture layer)
// ---------------------------------------------------------------------------

#[test]
fn pointer_wheel_and_pinch_fuzz_never_corrupts_the_view_or_the_boxes() {
    let mut rig_ports = HashMap::new();
    let ports = pm::Ports { audio_in: true, audio_out: vec!["A".into()], notes_in: true, notes_out: vec!["N".into()], mod_in: vec!["X: i".into()], mod_out: vec!["X: o".into()], ..Default::default() };
    for n in ["A", "B", "C", "D", "E"] { rig_ports.insert(n.to_string(), ports.clone()); }
    let mut p = Patch::new("Fuzz");
    for (i, n) in ["A", "B", "C", "D", "E"].iter().enumerate() { p.add_at(n, i as f32 * 100.0, (i % 2) as f32 * 80.0); }
    p.links.push(Link::Audio { from: "A".into(), to: "B".into(), port: 0, out: 0 });
    p.links.push(Link::Notes { from: "C".into(), to: "D".into() });
    let cab = pm::bundle(pm::cables(&p));
    let scene = pm::scene(&p, &rig_ports, &cab);
    let scene_sel = pm::scene_selected(&p, &rig_ports, &cab, "A");
    let mut g = pm::Gesture::default();
    let mut rng = Rng(99);
    let mut t = 0.0f32;
    let mut acts = 0usize;
    let start = std::time::Instant::now();
    for i in 0..400_000 {
        let sc = if rng.chance(0.3) { &scene_sel } else { &scene };
        // Mostly sane coordinates around the canvas, sometimes the nasty ones.
        let (sx, sy) = if rng.chance(0.15) { (rng.nasty(), rng.nasty()) } else { (rng.f() * 800.0 - 100.0, rng.f() * 600.0 - 100.0) };
        t += rng.f() * 0.2;
        let a = match rng.below(9) {
            0 => { g.down(sc, sx, sy, if rng.chance(0.05) { rng.nasty() } else { t }); vec![] }
            1 | 2 => g.moved(sx, sy),
            3 => g.up(sc, sx, sy),
            4 => g.tick(if rng.chance(0.05) { rng.nasty() } else { t }),
            5 => { g.wheel(sx, sy, rng.nasty()); vec![] }
            6 => { g.pinch_start(); g.pinch(sx, sy, rng.nasty()); vec![] }
            7 => { g.step(if rng.chance(0.5) { 1 } else { -1 }, rng.nasty(), rng.nasty()); vec![] }
            _ => { g.cancel(); vec![] }
        };
        for act in a {
            acts += 1;
            if let pm::Act::MoveBox { bx, x, y } = act {
                assert!(x.is_finite() && y.is_finite(), "op {i}: a drag asked for {x},{y}");
                assert!(bx < p.boxes.len());
                p.move_box(&p.boxes[bx].app.clone(), x, y);
            }
        }
        let v = g.view;
        assert!(v.x.is_finite() && v.y.is_finite() && v.z.is_finite(), "op {i}: view is {v:?}");
        assert!((pm::ZOOM_MIN..=pm::ZOOM_MAX).contains(&v.z), "op {i}: zoom {} escaped the limits", v.z);
        assert!(v.x.abs() <= pm::WORLD_LIMIT && v.y.abs() <= pm::WORLD_LIMIT);
    }
    check_boxes_only(&p);
    // The view helpers directly, with every nasty argument.
    for _ in 0..20_000 {
        let mut v = pm::View::default();
        v.zoom_at(rng.nasty(), rng.nasty(), rng.nasty());
        v.pan_screen(rng.nasty(), rng.nasty());
        let f = pm::View::fit(&[(rng.nasty(), rng.nasty()), (rng.nasty(), rng.nasty())], rng.nasty(), rng.nasty(), rng.nasty());
        for v in [v, f] {
            assert!(v.x.is_finite() && v.y.is_finite() && v.z.is_finite() && v.z >= pm::ZOOM_MIN && v.z <= pm::ZOOM_MAX, "{v:?}");
        }
        let mut v = pm::View::default();
        v.ensure_visible(rng.nasty(), rng.nasty(), rng.nasty(), rng.nasty());
        assert!(v.x.is_finite() && v.y.is_finite() && v.z.is_finite(), "{v:?}");
    }
    eprintln!("gesture fuzz: 400000 events, {acts} acts in {:?}", start.elapsed());
}

fn check_boxes_only(p: &Patch) {
    for b in &p.boxes {
        assert!(b.x.is_finite() && b.y.is_finite() && b.x.abs() <= 20_000.0 && b.y.abs() <= 20_000.0, "{b:?}");
    }
}

// ---------------------------------------------------------------------------
// Extremes: every port wired, every dial stacked, hundreds of cables
// ---------------------------------------------------------------------------

fn rss_kb() -> usize {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap_or(0)
}

#[test]
fn every_app_wired_to_every_compatible_port_and_every_dial_stacked_to_the_limit() {
    let mut rig = Rig::new(None);
    let mut p = Patch::new("Everything");
    for n in rig.names() { p.add(&n); }
    let names = rig.names();
    let t0 = std::time::Instant::now();
    let (mut audio_ok, mut audio_no, mut notes_ok, mut notes_no) = (0, 0, 0, 0);
    let mut why: HashMap<String, usize> = HashMap::new();
    for a in &names {
        for b in &names {
            for kind in 0..2 {
                if let Ok(pm::Plan::Link(l)) = pm::plan(&rig.ports, kind, a, b) {
                    match plug(&mut p, l, &mut rig) {
                        Ok(()) => if kind == 0 { audio_ok += 1 } else { notes_ok += 1 },
                        Err(e) => { *why.entry(e).or_default() += 1; if kind == 0 { audio_no += 1 } else { notes_no += 1 } }
                    }
                }
            }
        }
    }
    eprintln!("EXTREMES wiring: audio {audio_ok} ok / {audio_no} refused, notes {notes_ok} ok / {notes_no} refused in {:?}; refusals: {why:?}", t0.elapsed());
    assert_eq!(audio_no + notes_no, 0, "everything the map offers can be made: {why:?}");
    check(&rig, &p).expect("after wiring every audio and note port");
    // One dial takes exactly MAX_STACK sources; the next is refused in words.
    let dial = "Plaits: Harmonics";
    let sources: Vec<String> = rig.ports.values().flat_map(|q| q.mod_out.iter().cloned()).filter(|s| !s.starts_with("Plaits")).collect();
    let mut made = 0;
    for s in sources.iter() {
        if made == MAX_STACK { break; }
        if plug(&mut p, pm::mod_link(s, dial), &mut rig).is_ok() { made += 1; }
    }
    assert_eq!(made, MAX_STACK);
    let err = plug(&mut p, pm::mod_link(sources.last().unwrap(), dial), &mut rig).unwrap_err();
    assert!(err.contains("already has"), "the ninth source is refused in words: {err}");
    assert_eq!(p.mods_into(dial).len(), MAX_STACK);
    check(&rig, &p).expect("a full stack");
    // Fill the CV Tools lanes with more full stacks until the device says no more.
    let dials: Vec<String> = rig.ports.values().flat_map(|q| q.mod_in.iter().cloned()).filter(|d| d != dial).collect();
    let mut refused = None;
    'outer: for d in dials.iter().take(40) {
        for s in sources.iter().take(MAX_STACK) {
            if let Err(e) = plug(&mut p, pm::mod_link(s, d), &mut rig) { refused = Some(e); break 'outer; }
        }
    }
    let mods = p.links.iter().filter(|l| matches!(l, Link::Mod { .. })).count();
    eprintln!("EXTREMES mod cables made before the device said no: {mods} ({refused:?})");
    assert!(refused.as_deref().is_some_and(|e| e.contains("no free CV lane")), "the lanes run out in words: {refused:?}");
    check(&rig, &p).expect("a device out of lanes is still consistent");
    // Taking them all away gives every lane and binding back, and they can be made again.
    let total = p.links.len();
    for i in (0..p.links.len()).rev() { p.unlink(i, &mut rig.apps, &rig.w); }
    assert!(p.links.is_empty());
    check(&rig, &p).expect("empty again");
    let again = (0..mods).filter(|i| plug(&mut p, pm::mod_link(&sources[i % sources.len()], &dials[i % dials.len()]), &mut rig).is_ok()).count();
    assert!(again >= mods.min(60), "lanes are reusable after unlinking all {total}: only {again} of {mods} again");
    check(&rig, &p).expect("rebuilt");
}

#[test]
fn the_map_layer_stays_fast_and_leak_free_with_hundreds_of_cables() {
    let rig = Rig::new(None);
    let names = rig.names();
    let mut rng = Rng(5);
    let mut p = Patch::new("Big");
    for (i, n) in names.iter().enumerate() { p.add_at(n, (i % 10) as f32 * 190.0, (i / 10) as f32 * 160.0); }
    let outs: Vec<&String> = names.iter().filter(|n| rig.ports[*n].has_out(pm::Kind::Mod)).collect();
    let ins: Vec<&String> = names.iter().filter(|n| rig.ports[*n].has_in(pm::Kind::Mod)).collect();
    for _ in 0..1500 {
        let (a, b) = (outs[rng.below(outs.len())], ins[rng.below(ins.len())]);
        let (s, t) = (&rig.ports[a].mod_out, &rig.ports[b].mod_in);
        let l = pm::mod_link(&s[rng.below(s.len())], &t[rng.below(t.len())]);
        if !p.links.contains(&l) { p.links.push(l); }
    }
    for _ in 0..200 {
        let (a, b) = (names[rng.below(names.len())].clone(), names[rng.below(names.len())].clone());
        p.links.push(Link::Audio { from: a.clone(), to: b.clone(), port: 0, out: 0 });
        p.links.push(Link::Notes { from: b, to: a });
    }
    let n_links = p.links.len();
    let frame = |p: &Patch, rig: &Rig, k: usize| {
        let cab = pm::bundle(pm::cables(p));
        let sc = pm::scene_selected(p, &rig.ports, &cab, &names[k % names.len()]);
        let v = pm::View { x: 0.0, y: 0.0, z: 0.5 };
        let mut hits = 0;
        for i in 0..40 { if pm::hit(&sc, &v, i as f32 * 20.0, i as f32 * 13.0) != pm::Hit::Empty { hits += 1; } }
        let rows: usize = p.boxes.iter().map(|b| pm::zoom_rows(&b.app, &rig.ports[&b.app], p).len()).sum();
        let bs = pm::bus_sources(&rig.ports, p).len() + pm::bus_targets(&rig.ports, p).len() + pm::wires(p).len();
        let comp = pm::compat(&rig.ports, p, &names[k % names.len()]).len();
        (cab.len(), hits, rows, bs, comp)
    };
    // Warm up, then time and watch memory over several batches.
    for k in 0..20 { std::hint::black_box(frame(&p, &rig, k)); }
    let mut times = Vec::new();
    let mut rss = Vec::new();
    for batch in 0..4 {
        let t = std::time::Instant::now();
        for k in 0..60 { std::hint::black_box(frame(&p, &rig, k)); }
        times.push(t.elapsed().as_secs_f64() * 1000.0 / 60.0);
        rss.push(rss_kb());
        let _ = batch;
    }
    let one = frame(&p, &rig, 0);
    eprintln!("MAP {n_links} cables on {} boxes: whole-frame model work, ms per frame by batch {times:.2?}; RSS KB per batch {rss:?}; sizes {one:?}", p.boxes.len());
    assert!(times.iter().all(|t| *t < 100.0), "a frame of the map's model work took {times:?} ms");
    // RSS is process-wide (other tests run beside this one), so it is only reported; the
    // assertion is that a frame makes exactly as many allocator calls late as early.
    let calls = |k: usize| crate::apps::studio::tests::alloc_guard::count(|| std::hint::black_box(frame(&p, &rig, k))).1;
    let (early, late) = (calls(0), { for k in 0..100 { std::hint::black_box(frame(&p, &rig, k)); } calls(0) });
    eprintln!("MAP allocator calls per frame: first {early}, after 100 more frames {late}");
    assert_eq!(early, late, "a frame of the map's model work allocates the same each time (no growth)");
    // The scan-heavy parts alone, per call.
    let t = std::time::Instant::now();
    for _ in 0..100 { std::hint::black_box(pm::bundle(pm::cables(&p))); }
    eprintln!("MAP bundle(cables) with {n_links} cables: {:.2} ms", t.elapsed().as_secs_f64() * 10.0);
}

// ---------------------------------------------------------------------------
// Real-time safety: the audio thread while the UI thread edits the patch
// ---------------------------------------------------------------------------

#[derive(Default, Debug)]
struct Phase {
    blocks: usize,
    worst_us: u128,
    times_us: Vec<u32>,
    allocs: HashMap<String, usize>,
    nonfinite: usize,
}

#[test]
fn the_audio_thread_never_allocates_or_stalls_while_the_patch_is_edited() {
    use crate::apps::studio::tests::alloc_guard;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let ids = ["plaits", "marbles", "clouds", "cv_tools", "stages", "braids", "rings", "tides", "warps", "peaks", "streams", "elements"];
    let mut rig = Rig::new(Some(&ids));
    let names = rig.names();
    let mut p = Patch::new("rt");
    for n in &names { p.add(n); }
    let mut rng = Rng(11);
    for _ in 0..200 {
        if let Some(l) = random_link(&rig, &p, &mut rng) { let _ = plug(&mut p, l, &mut rig); }
    }
    let mut procs = Vec::new();
    for (n, a) in rig.apps.iter_mut() {
        a.on_enter();
        if let Some(pr) = a.audio_processor() { procs.push((n.clone(), pr)); }
    }
    assert!(procs.len() >= 8, "most of the chosen apps have audio processors: {}", procs.len());
    let phase = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = std::sync::mpsc::channel();
    let (ph, st) = (Arc::clone(&phase), Arc::clone(&stop));
    let audio = std::thread::spawn(move || {
        let mut res = [Phase::default(), Phase::default()];
        let mut buf = vec![0.0f32; 512];
        while !st.load(Ordering::Relaxed) {
            let k = ph.load(Ordering::Relaxed).min(1);
            let t = std::time::Instant::now();
            for (n, pr) in procs.iter_mut() {
                buf.fill(0.0);
                let ((), c) = alloc_guard::count(|| pr.process(&mut buf, 2, 48_000.0));
                if c > 0 { *res[k].allocs.entry(n.clone()).or_default() += c; }
                res[k].nonfinite += buf.iter().filter(|x| !x.is_finite()).count();
            }
            let us = t.elapsed().as_micros();
            res[k].blocks += 1;
            res[k].worst_us = res[k].worst_us.max(us);
            res[k].times_us.push(us as u32);
            std::thread::sleep(std::time::Duration::from_micros(300));
        }
        let _ = tx.send(res);
    });
    std::thread::sleep(std::time::Duration::from_millis(1200));
    phase.store(1, Ordering::Relaxed);
    // The UI thread edits as fast as it can for 4 seconds.
    let mut errs = HashMap::new();
    let t0 = std::time::Instant::now();
    let mut edits = 0;
    while t0.elapsed().as_secs_f32() < 4.0 {
        step(&mut rig, &mut p, &mut rng, &mut errs);
        edits += 1;
    }
    stop.store(true, Ordering::Relaxed);
    let res = rx.recv_timeout(std::time::Duration::from_secs(20)).expect("the audio thread finished: no deadlock");
    audio.join().unwrap();
    let pct = |ph: &Phase, q: f32| { let mut t = ph.times_us.clone(); t.sort_unstable(); t.get(((t.len() as f32 * q) as usize).min(t.len().saturating_sub(1))).copied().unwrap_or(0) };
    eprintln!("RT idle:    {} blocks, median {} us, p99 {} us, worst {} us, allocs {:?}", res[0].blocks, pct(&res[0], 0.5), pct(&res[0], 0.99), res[0].worst_us, res[0].allocs);
    eprintln!("RT editing: {} blocks during {edits} patch edits, median {} us, p99 {} us, worst {} us, allocs {:?}", res[1].blocks, pct(&res[1], 0.5), pct(&res[1], 0.99), res[1].worst_us, res[1].allocs);
    assert!(res[1].blocks > 100, "the audio thread kept running");
    assert!(res[0].nonfinite + res[1].nonfinite == 0, "audio stayed finite, feedback cables included: {} / {}", res[0].nonfinite, res[1].nonfinite);
    for (app, n) in &res[1].allocs {
        assert!(res[0].allocs.contains_key(app), "editing the patch made {app}'s audio thread allocate {n} times (idle: none)");
    }
    assert!(!res[1].allocs.contains_key("CV Tools"), "CV Tools never allocates on the audio thread");
    assert!(res[1].worst_us < 50_000, "worst block while editing: {} us", res[1].worst_us);
    check(&rig, &p).expect("the patch is still consistent after the storm");
}

// ---------------------------------------------------------------------------
// Regression tests for the bugs the stress runs found
// ---------------------------------------------------------------------------

#[test]
fn a_cable_into_a_mixer_strip_or_a_loom_track_belongs_to_the_app_that_declared_it() {
    let mut rig = Rig::new(Some(&["marbles", "plaits", "loom"]));
    let mut p = Patch::new("Owners");
    for a in ["Marbles", "Plaits", "Loom"] { p.add(a); }
    let loom_in = rig.ports["Loom"].mod_in.iter().find(|n| n.starts_with("Loom T1: ")).cloned().expect("Loom declares track dials");
    let loom_out = rig.ports["Loom"].mod_out.iter().find(|n| n.starts_with("Loom T1: ")).cloned().expect("and track outputs");
    for (s, t) in [("Marbles: X1", "Mixer: Plaits Level"), ("Marbles: X1", loom_in.as_str()), (loom_out.as_str(), "Plaits: Harmonics")] {
        plug(&mut p, pm::mod_link(s, t), &mut rig).unwrap_or_else(|e| panic!("{s} -> {t}: {e}"));
    }
    check(&rig, &p).expect("every cable joins two boxes of the map");
    assert_eq!(pm::cables(&p).len(), 3, "all three cables are drawn: none names an app that is not a box");
    assert_eq!(p.links_of("Plaits").len(), 2, "the Plaits box owns its strip level and its dial");
    let gone = p.remove("Plaits");
    assert_eq!(gone.len(), 2, "taking Plaits off the map takes its mixer-level and dial cables");
    let gone = p.remove("Loom");
    assert_eq!(gone.len(), 1, "taking Loom off the map takes the cable into its track");
}

#[test]
fn a_new_note_route_or_effect_feeder_replaces_the_old_cable_in_the_record_too() {
    let mut rig = Rig::new(None);
    let mut p = Patch::new("Replace");
    let notes_in: Vec<String> = rig.names().into_iter().filter(|n| rig.ports[n].notes_in && n != "Pads").take(2).collect();
    let fx: Vec<String> = rig.names().into_iter().filter(|n| rig.ports[n].audio_in).take(1).collect();
    let srcs: Vec<String> = rig.names().into_iter().filter(|n| !rig.ports[n].audio_out.is_empty() && !fx.contains(n)).take(2).collect();
    for a in notes_in.iter().chain(fx.iter()).chain(srcs.iter()).chain(std::iter::once(&"Pads".to_string())) { p.add(a); }
    let l = |from: &str, to: &str| Link::Notes { from: from.into(), to: to.into() };
    p.link(l("Pads", &notes_in[0]), &mut rig.apps, &rig.roles, &rig.w).unwrap();
    p.link(l("Pads", &notes_in[1]), &mut rig.apps, &rig.roles, &rig.w).unwrap();
    // Pads is the exception: a second instrument is a second cable (its fan), not a replacement.
    assert_eq!(p.links.len(), 2, "Pads plays both: {:?}", p.links);
    check(&rig, &p).unwrap();
    let a = |from: &str| Link::Audio { from: from.into(), to: fx[0].clone(), port: 0, out: 0 };
    p.link(a(&srcs[0]), &mut rig.apps, &rig.roles, &rig.w).unwrap();
    p.link(a(&srcs[1]), &mut rig.apps, &rig.roles, &rig.w).unwrap();
    let audio = p.links.iter().filter(|l| matches!(l, Link::Audio { .. })).count();
    assert_eq!(audio, 1, "an effect has one input, so one cable");
    let lvl = |app: &str| crate::rig::source_gate(&rig.w.audio, app).map(|g| g.dry());
    if let Some(v) = lvl(&srcs[0]) { assert!(v > 0.5, "the source that lost the effect is back in the Mixer ({v})"); }
    if let Some(v) = lvl(&srcs[1]) { assert!(v < 0.5, "the one that took it is an insert ({v})"); }
    check(&rig, &p).unwrap();
}

#[test]
fn nan_and_infinity_never_reach_a_patch_that_is_saved() {
    let mut rig = Rig::new(Some(&["marbles", "plaits"]));
    let mut p = Patch::new("Nan");
    p.add_at("Marbles", f32::NAN, f32::INFINITY);
    p.add_at("Plaits", f32::NEG_INFINITY, 5.0);
    p.move_box("Plaits", f32::NAN, f32::NAN);
    plug(&mut p, Link::Mod { source: "Marbles: X1".into(), target: "Plaits: Harmonics".into(), depth: f32::NAN, lane: 0, invert: false }, &mut rig).unwrap();
    p.set_mod(0, f32::NAN, false, &mut rig.apps, &rig.w).unwrap();
    p.set_mod(0, f32::INFINITY, true, &mut rig.apps, &rig.w).unwrap();
    check(&rig, &p).expect("everything finite and in range");
    let dir = scratch("nan");
    let mut book = PatchBook { patches: vec![p] };
    book.save_in(0, &dir).unwrap();
    assert_eq!(PatchBook::load_from(&dir).patches.len(), 1, "and the saved file loads (a NaN is written as null, which cannot)");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn closing_a_patch_gives_back_every_cable_and_every_mixer_cut() {
    let mut rig = Rig::new(Some(&["marbles", "plaits", "clouds"]));
    let mut p = Patch::new("Close");
    for a in ["Marbles", "Plaits", "Clouds", "CV Tools"] { p.add(a); }
    plug(&mut p, Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 }, &mut rig).unwrap();
    plug(&mut p, pm::mod_link("Marbles: X1", "Plaits: Harmonics"), &mut rig).unwrap();
    p.set_in_mixer("Clouds", false, &mut rig.apps, &rig.w);
    let lvl = |app: &str| crate::rig::source_gate(&rig.w.audio, app).map(|g| g.dry());
    assert_eq!(lvl("Clouds"), Some(0.0));
    p.release_all(&mut rig.apps, &rig.w);
    assert_eq!(lvl("Clouds"), Some(1.0), "the cut Mixer channel is open again");
    assert_eq!(lvl("Plaits"), Some(1.0), "the insert's source is back in the Mixer");
    let bound: usize = (0..rig.w.modbus.len()).map(|t| rig.w.modbus.sources_of_target(t).len()).sum();
    assert_eq!(bound, 0);
}

#[test]
fn patching_o_and_c_over_and_over_is_safe_and_leaves_the_firmware_usable() {
    let mut rig = Rig::new(Some(&["oc", "plaits", "marbles", "clouds"]));
    let mut p = Patch::new("OC");
    for n in rig.names() { p.add(&n); }
    let mut rng = Rng(3);
    let mut errs = HashMap::new();
    for i in 0..300 {
        step(&mut rig, &mut p, &mut rng, &mut errs);
        check(&rig, &p).unwrap_or_else(|e| panic!("step {i}: {e}"));
    }
    for i in (0..p.links.len()).rev() { p.unlink(i, &mut rig.apps, &rig.w); }
}

// ---------------------------------------------------------------------------
// Copies of apps (src/instances.rs) under the same kind of storm
// ---------------------------------------------------------------------------

#[test]
fn copies_added_cabled_deleted_and_swapped_between_patches_never_leak_or_break_the_audio() {
    use crate::instances::{next_name, tests::fx};
    use crate::patch::PBox;
    // Copies are a process-wide set (`util::instance::live`): take the turn the instance tests take, or their before / after counts see these.
    let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = fx(&["plaits", "clouds", "rings", "braids", "pads", "marbles", "cv_tools", "mixer"]);
    f.patches[0].add("Pads");
    f.patches[0].add("Marbles");
    f.patches[0].add("Plaits");
    f.patches[0].add("Clouds");
    f.patches.push(Patch::new("second"));
    f.patches[1].add("Pads");
    for p in ["Pads", "Marbles", "Plaits", "Clouds"] {
        let i = f.apps.iter().position(|(n, _)| n == p).unwrap();
        f.apps[i].1.on_enter();
    }
    let baseline = f.snapshot();
    let mut rng = Rng(0xC10E);
    let (mut made, mut refused, mut cabled, mut deleted, mut swaps) = (0, 0, 0, 0, 0);
    let mut active = 0usize;
    for step in 0..400 {
        match rng.below(8) {
            0 | 1 => {
                let base = ["Plaits", "Clouds", "Rings", "Braids"][rng.below(4)];
                match next_name(&f.patches, active, &f.host.installed, base) {
                    Ok(name) => {
                        f.patches[active].add_copy(base, &name, rng.f() * 800.0, rng.f() * 500.0, Vec::new());
                        made += 1;
                    }
                    Err(_) => refused += 1,
                }
            }
            2 | 3 => {
                let names: Vec<String> = f.patches[active].boxes.iter().filter(|b| b.copy_of.is_some()).map(|b| b.app.clone()).collect();
                if !names.is_empty() {
                    let n = &names[rng.below(names.len())];
                    f.patches[active].remove(n);
                    deleted += 1;
                }
            }
            4 => {
                active = rng.below(2);
                swaps += 1;
            }
            _ => {
                // A random cable between two apps on the open patch (most are refused: wrong kinds).
                let boxes: Vec<String> = f.patches[active].boxes.iter().map(|b| b.app.clone()).collect();
                let live: Vec<&String> = boxes.iter().filter(|n| f.apps.iter().any(|(a, _)| a == *n)).collect();
                if live.len() >= 2 {
                    let (a, b) = (live[rng.below(live.len())].clone(), live[rng.below(live.len())].clone());
                    let link = match rng.below(3) {
                        0 => Link::Notes { from: a, to: b },
                        1 => Link::Audio { from: a, to: b, port: 0, out: 0 },
                        _ => Link::Mod { source: "Marbles: X1".into(), target: format!("{b}: Timbre"), depth: 0.4, lane: 0, invert: false },
                    };
                    if f.patches[active].link(link, &mut f.apps, &f.roles, &f.w).is_ok() {
                        cabled += 1;
                    }
                }
            }
        }
        let rep = f.sync(active);
        assert!(rep.errors.iter().all(|e| !e.contains("panic")), "step {step}: {:?}", rep.errors);
        let want: std::collections::HashSet<_> = f.patches[active].instances().into_iter().map(|(n, _)| n).collect();
        let have: std::collections::HashSet<_> = f.host.live.iter().map(|l| l.name.clone()).collect();
        assert_eq!(want, have, "step {step}: the live copies are the open patch's copies");
        if step % 5 == 0 {
            for (k, (n, a)) in f.apps.iter_mut().enumerate() {
                if !n.is_empty() && crate::util::instance::is_copy(n) && k % 3 == 0 {
                    a.on_enter();
                    a.tick(&crate::instances::tests::held(48 + (k % 20) as u8));
                }
            }
            let (_, bad) = f.render(2);
            assert_eq!(bad, 0, "step {step}: audio stays finite");
        }
    }
    eprintln!("COPY STORM: made {made}, refused {refused}, cabled {cabled}, deleted {deleted}, patch swaps {swaps}");
    assert!(made > 40 && cabled > 5 && deleted > 20 && swaps > 20, "the storm did something");
    // Every box gone, every cable gone: back to where it began.
    for p in f.patches.iter_mut() {
        p.boxes.retain(|b: &PBox| b.copy_of.is_none());
        p.links.retain(|l| !crate::util::instance::is_copy(&l.from_app()) && !crate::util::instance::is_copy(&l.to_app()));
    }
    f.sync(active);
    f.sync(1 - active);
    f.sync(active);
    assert!(f.host.live.is_empty());
    assert_eq!(f.snapshot()[..11], baseline[..11], "after the storm every bus slot, jack, strip, processor and role is back");
}

/// A real CV Tools lane (Marbles: X1 into Plaits: Harmonics, depth 1) running on a rig, for the tests that put an
/// app's OWN cable (`CableOut` / MIDI map) on the same dial and check that the two add instead of overwriting.
pub struct StackBed {
    pub rig: Rig,
    pub patch: Patch,
    pub dial: usize,
    x1: usize,
    cv: Box<dyn crate::audio::AudioProcessor>,
}

impl StackBed {
    pub const DIAL: &'static str = "Plaits: Harmonics";
    pub fn new() -> StackBed {
        let mut rig = Rig::new(Some(&["marbles", "plaits"]));
        let mut patch = Patch::new("Stack");
        for a in ["Marbles", "Plaits", "CV Tools"] { patch.add(a); }
        patch.link(Link::Mod { source: "Marbles: X1".into(), target: Self::DIAL.into(), depth: 1.0, lane: 0, invert: false }, &mut rig.apps, &rig.roles, &rig.w).expect("the CV Tools lane");
        let cv_at = rig.apps.iter().position(|(n, _)| n == "CV Tools").unwrap();
        rig.apps[cv_at].1.on_enter();
        let cv = rig.apps[cv_at].1.audio_processor().unwrap();
        let x1 = rig.w.modbus.source_index("Marbles: X1").unwrap();
        let dial = rig.w.modbus.index_of(Self::DIAL).unwrap();
        StackBed { rig, patch, dial, x1, cv }
    }
    /// The dial's index + 1: what an app's "target" setting holds.
    pub fn target(&self) -> usize { self.dial + 1 }
    /// Marbles' X1 is held at `src`; CV Tools runs until its lane has settled; the dial as the app behind it reads it.
    pub fn settle(&mut self, src: f32) -> f32 {
        let mut out = [0.0f32; 1024];
        for _ in 0..200 {
            self.rig.w.modbus.set_source(self.x1, src);
            self.cv.process(&mut out, 2, 48_000.0);
        }
        self.rig.w.modbus.peek(self.dial).unwrap()
    }
    /// Runs `own` (the app's processor, or a CC) until it writes something other than zero (when `nonzero`), then
    /// moves the CV Tools lane from 0 to 0.3 with `own` idle: the dial must rise by exactly the lane's 0.3 and
    /// `own`'s share must still be there. Returns (dial with the lane at 0 = own's share, dial with the lane at 0.3).
    pub fn check(&mut self, mut own: impl FnMut(), nonzero: bool) -> (f32, f32) {
        let mut base = 0.0;
        for _ in 0..600 {
            own();
            base = self.settle(0.0);
            if !nonzero || base.abs() > 0.05 { break; }
        }
        if nonzero { assert!(base.abs() > 0.05, "the app wrote nothing into the dial ({base})"); }
        let with_lane = self.settle(0.3);
        assert!((with_lane - base - 0.3).abs() < 0.03, "the lane adds 0.3 on top of the app's own share: {base} -> {with_lane}");
        let again = self.settle(0.0);
        assert!((again - base).abs() < 0.03, "and letting go of the lane leaves the app's share: {again} vs {base}");
        (base, with_lane)
    }
}
