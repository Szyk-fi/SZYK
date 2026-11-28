//! Runtime copies of an app, for the Patch map only ("Plaits 2", "Plaits 3", ...).
//!
//! A copy is the same code with its own state: the registry builds it from a manifest derived from the
//! app's own (every port, bus and Mixer name carries the copy's name), `util::instance` renames what the
//! unchanged constructor registers while it runs, and the copy lives in the same `apps` list and audio
//! mix as an installed app, so the wiring code (`Patch::link`, `Roles`, `owner_of`) treats it as one more
//! app. Copies are never listed on Home, in Apps or the app list: only as boxes on the map.
//!
//! A copy exists only as a box in a patch file (name, base app, position, parameters). `Host::sync`
//! makes the live apps match the open patch: it builds the copies the patch has, and frees the ones it
//! does not (a deleted box, another patch opened), with every bus slot, jack, Mixer strip and audio
//! processor they made (leak tests: `instances::tests`). An unwired copy sleeps like any app that was
//! never opened (`LazyApp` builds the app only when something needs it).

use crate::app::{App, Input, Param};
use crate::audio::ActiveProcessor;
use crate::display::FrameBuffer;
use crate::manifest::AppManifest;
use crate::patch::{release_link, Patch};
use crate::registry::Registry;
use crate::rig::{Roles, Wiring};
use crate::util::instance as scope;
use std::rc::Rc;

/// Most copies of one app a patch may hold (the original, if it is on the map, is extra).
pub const MAX_PER_APP: usize = 20;
/// Most copies a patch may hold in all (each is a real running instance when it is wired).
pub const MAX_TOTAL: usize = 64;

/// Apps that can never be copied, with the reason shown to the user.
const NEVER: &[(&str, &str)] = &[
    ("mixer", "it is the one Mixer board of the device"),
    ("cv_tools", "it owns the CV lanes every modulation cable of the map uses"),
    ("pads", "it is the Pads source node: the device has one pair of hands"),
    ("studio", "it owns the project, the recorder and the link to the Mixer"),
    ("podcast", "it owns the recorder, the take folders and the pad files"),
    ("loom", "it has 111 modulation outputs and its own song files"),
    ("keyboard", "it is the device's keyboard: Pads and the keyboard route read its notes"),
    ("tempo", "it owns the shared clock"),
    ("master", "it is the final output stage (the master volume)"),
    ("scope", "it taps the master output: one per device"),
    ("yarns", "the Yarns firmware keeps its state in globals: there is one per process"),
    ("retro", "it is one game system: the ROM library, save states and controller belong to the device"),
];

#[cfg(test)]
/// Apps whose source writes files but never to a path a second instance would also write: the Collection
/// family only writes a recording under a unique timestamped name and a sidecar next to the media file
/// it describes (that metadata belongs to the media, so every copy should see it). Every other app that
/// writes keeps its files under `util::instance::save_key` (`saves/<app>` for the original, `saves/<app>-N`
/// for copy N), found by the source scan in the tests.
const SHARES_BY_DESIGN: &[&str] = &["collection"];

/// Why `m` cannot be copied, or `None` when it can.
pub fn why_not(m: &AppManifest) -> Option<String> {
    if m.clone_of.is_some() {
        return Some("it is already a copy".into());
    }
    if let Some((_, why)) = NEVER.iter().find(|(id, _)| *id == m.id) {
        return Some((*why).into());
    }
    match m.category.as_str() {
        "system" => return Some("it is a system service: there is one per device".into()),
        "cv" => return Some("it is a CV tool that owns the device's CV outputs".into()),
        "library" => return Some("it reads and writes the SD card and the network, which a copy would share".into()),
        _ => {}
    }
    if m.grid_client.is_some() {
        return Some("it plays the one shared grid".into());
    }
    if m.audio_outputs.is_empty() && !m.notes_in && !m.audio_in {
        return Some("it makes no sound of its own".into());
    }
    None
}

pub fn copyable(m: &AppManifest) -> bool {
    why_not(m).is_none()
}

/// "Plaits 2" for copy 2 of "Plaits" (1 is the original, plain).
pub fn clone_name(base: &str, n: usize) -> String {
    if n <= 1 { base.to_string() } else { format!("{base} {n}") }
}

/// The number in a copy's name, if `name` is a copy of `base`.
pub fn number_of(base: &str, name: &str) -> Option<usize> {
    name.strip_prefix(base)?.strip_prefix(' ')?.parse::<usize>().ok().filter(|n| *n >= 2)
}

/// The name prefixes the copy renames, each to its own numbered form.
pub fn bases_of(base: &AppManifest, n: usize) -> Vec<(String, String)> {
    let mut v = vec![(base.name.clone(), clone_name(&base.name, n))];
    for name in base.audio_outputs.iter().chain(&base.mod_inputs).chain(&base.mod_outputs).chain(&base.note_outputs) {
        let p = crate::modbus::split_name(name).0;
        if p != "Mixer" && !v.iter().any(|(b, _)| b == p) {
            v.push((p.to_string(), format!("{p} {n}")));
        }
    }
    v
}

/// The manifest of copy `n` of `base`: every name it declares is the base's with the copy's name.
pub fn derive(base: &AppManifest, n: usize) -> AppManifest {
    let bases = bases_of(base, n);
    let r = |list: &[String]| list.iter().map(|s| scope::rename_with(&bases, s).into_owned()).collect::<Vec<_>>();
    AppManifest {
        id: format!("{}~{n}", base.id),
        name: clone_name(&base.name, n),
        module: Some(base.module().to_string()),
        category: base.category.clone(),
        description: base.description.clone(),
        studio_tag: base.studio_tag.clone(),
        audio_outputs: r(&base.audio_outputs),
        audio_in: base.audio_in,
        audio_in_ports: base.audio_in_ports.clone(),
        notes_in: base.notes_in,
        note_outputs: r(&base.note_outputs),
        mod_inputs: r(&base.mod_inputs),
        mod_outputs: r(&base.mod_outputs),
        port_kinds: base.port_kinds.iter().map(|(k, v)| (scope::rename_with(&bases, k).into_owned(), v.clone())).collect(),
        grid_client: None,
        data: base.data.clone(),
        icon: base.icon.clone(),
        firmware: base.firmware.clone(),
        dir: base.dir.clone(),
        clone_of: Some(base.name.clone()),
    }
}

/// An app slot that was a copy (the apps list keeps its indices stable).
struct Placeholder;
impl App for Placeholder {
    fn tick(&mut self, _: &Input) {}
    fn draw(&mut self, _: &mut FrameBuffer) {}
}

/// One live copy.
pub struct Live {
    pub name: String,
    pub base: String,
    pub id: String,
    pub manifest: AppManifest,
}

/// What `Host::sync` did, for the map to say.
#[derive(Default, Debug)]
pub struct Report {
    pub spawned: Vec<String>,
    pub freed: Vec<String>,
    pub errors: Vec<String>,
    /// A live copy's parameters changed and the patch file should be written.
    pub params_changed: bool,
}

pub struct Host {
    registry: Rc<Registry>,
    engine: ActiveProcessor,
    pub installed: Vec<AppManifest>,
    pub live: Vec<Live>,
    /// The patch (`Patch::uid`) the live copies belong to.
    pub live_uid: u64,
    frames: u32,
}

/// How often (in `sync` calls, one per map frame) live copies' parameters are looked at.
const CAPTURE_EVERY: u32 = 30;

impl Host {
    pub fn new(registry: Rc<Registry>, engine: ActiveProcessor, installed: Vec<AppManifest>) -> Host {
        Host { registry, engine, installed, live: Vec::new(), live_uid: 0, frames: 0 }
    }

    pub fn installed(&self, name: &str) -> Option<&AppManifest> {
        self.installed.iter().find(|m| m.name == name)
    }

    /// The manifest of a live or loaded copy: derived on demand for a box whose copy is not live.
    pub fn manifest_for(&self, base: &str, name: &str) -> Option<AppManifest> {
        let bm = self.installed(base)?;
        Some(derive(bm, number_of(base, name)?))
    }

    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    /// Builds copy `name` of `base` (UI thread; allocation is fine here). The app is not constructed until
    /// something needs it, like any installed app; unwired it does no work.
    pub fn spawn(&mut self, apps: &mut Vec<(String, Box<dyn App>)>, roles: &mut Roles, base: &str, name: &str) -> Result<(), String> {
        if self.live.iter().any(|l| l.name == name) {
            return Ok(());
        }
        let bm = self.installed(base).ok_or_else(|| format!("{base} is not installed"))?.clone();
        if let Some(why) = why_not(&bm) {
            return Err(format!("{base} cannot be copied: {why}."));
        }
        let n = number_of(base, name).ok_or_else(|| format!("{name} is not a copy of {base}"))?;
        if self.live.len() >= MAX_TOTAL {
            return Err(format!("{MAX_TOTAL} copies is the most the device runs at once."));
        }
        if apps.iter().any(|(a, _)| a == name) {
            return Err(format!("{name} is already an app on this device."));
        }
        let (derived, mut app) = self.registry.build_clone(&bm, n)?;
        if let Some(p) = app.audio_processor() {
            self.engine.add_tagged(&derived.id, p);
        }
        match apps.iter().position(|(a, _)| a.is_empty()) {
            Some(i) => apps[i] = (name.to_string(), app),
            None => apps.push((name.to_string(), app)),
        }
        roles.add(derived.clone());
        scope::mark_copy(name, true);
        self.live.push(Live { name: name.to_string(), base: base.to_string(), id: derived.id.clone(), manifest: derived });
        Ok(())
    }

    /// Frees copy `name`: its audio leaves the mix, the app is dropped, and every bus slot, jack, Mixer strip
    /// and note slot it made is handed back. The cables on it must have been released first.
    pub fn despawn(&mut self, apps: &mut Vec<(String, Box<dyn App>)>, roles: &mut Roles, w: &Wiring, name: &str) {
        let Some(k) = self.live.iter().position(|l| l.name == name) else { return };
        let live = self.live.remove(k);
        // The audio callback holds the mix while it renders, so once this returns it is not inside the copy.
        self.engine.remove(&live.id);
        if let Some(i) = apps.iter().position(|(a, _)| a == name) {
            let (_, app) = std::mem::replace(&mut apps[i], (String::new(), Box::new(Placeholder)));
            drop(app);
        }
        while apps.last().is_some_and(|(a, _)| a.is_empty()) {
            apps.pop();
        }
        w.modbus.release_owner(&live.id);
        w.audio.release_owner(&live.id, &live.name);
        w.mixer.release_owner(&live.id);
        w.notes.release_owner(&live.id, &live.name);
        roles.remove(name);
        scope::mark_copy(name, false);
    }

    /// Makes the live copies the ones the open patch (`active`) holds. See the module comment.
    pub fn sync(&mut self, patches: &mut [Patch], active: usize, apps: &mut Vec<(String, Box<dyn App>)>, roles: &mut Roles, w: &Wiring) -> Report {
        let mut rep = Report::default();
        self.frames = self.frames.wrapping_add(1);
        let Some(cur) = patches.get(active) else { return rep };
        let uid = cur.uid;
        let wanted = cur.instances();
        let leaving: Vec<String> = self.live.iter().filter(|l| self.live_uid != uid || !wanted.iter().any(|(n, _)| *n == l.name)).map(|l| l.name.clone()).collect();
        if !leaving.is_empty() {
            // The patch they belong to keeps their parameters and (as records) their cables.
            if let Some(owner) = patches.iter_mut().find(|p| p.uid == self.live_uid) {
                self.capture(owner, apps, &leaving);
                owner.suspend(&leaving, apps, w);
            }
            for n in &leaving {
                self.despawn(apps, roles, w, n);
                rep.freed.push(n.clone());
            }
        }
        self.live_uid = uid;
        let patch = &mut patches[active];
        let mut fresh = Vec::new();
        for (name, base) in wanted {
            if self.live.iter().any(|l| l.name == name) {
                continue;
            }
            match self.spawn(apps, roles, &base, &name) {
                Ok(()) => {
                    let params = patch.boxes.iter().find(|b| b.app == name).map(|b| b.params.clone()).unwrap_or_default();
                    if !params.is_empty() {
                        if let Some(a) = apps.iter_mut().find(|(n, _)| *n == name) {
                            a.1.restore_params(&params);
                        }
                    }
                    fresh.push(name.clone());
                    rep.spawned.push(name);
                }
                Err(e) => rep.errors.push(e),
            }
        }
        if !fresh.is_empty() {
            rep.errors.extend(patch.relink(&fresh, apps, roles, w));
        }
        if self.frames % CAPTURE_EVERY == 0 {
            let names: Vec<String> = self.live.iter().map(|l| l.name.clone()).collect();
            rep.params_changed = self.capture(patch, apps, &names);
        }
        rep
    }

    /// Copies the live parameters of the named copies into the patch's boxes. True if any changed.
    pub fn capture(&self, patch: &mut Patch, apps: &[(String, Box<dyn App>)], names: &[String]) -> bool {
        let mut changed = false;
        for n in names {
            let Some(app) = apps.iter().find(|(a, _)| a == n) else { continue };
            let params: Vec<Param> = app.1.instance_params().into_iter().take(crate::patch::MAX_PARAMS).collect();
            if params.is_empty() {
                continue;
            }
            if let Some(b) = patch.boxes.iter_mut().find(|b| &b.app == n) {
                if b.params != params {
                    b.params = params;
                    changed = true;
                }
            }
        }
        changed
    }

    /// Frees every live copy (the map is closed or the process ends).
    pub fn free_all(&mut self, patches: &mut [Patch], apps: &mut Vec<(String, Box<dyn App>)>, roles: &mut Roles, w: &Wiring) {
        let names: Vec<String> = self.live.iter().map(|l| l.name.clone()).collect();
        if let Some(owner) = patches.iter_mut().find(|p| p.uid == self.live_uid) {
            self.capture(owner, apps, &names);
            owner.suspend(&names, apps, w);
        }
        for n in &names {
            self.despawn(apps, roles, w, n);
        }
        self.live_uid = 0;
    }
}

/// Why a new copy of `base` cannot be added to `patch`, or the name it would get.
pub fn next_name(patches: &[Patch], active: usize, installed: &[AppManifest], base: &str) -> Result<String, String> {
    let bm = installed.iter().find(|m| m.name == base).ok_or_else(|| format!("{base} is not installed"))?;
    if let Some(why) = why_not(bm) {
        return Err(format!("{base} cannot be copied: {why}."));
    }
    let cur = patches.get(active).ok_or("there is no open patch")?;
    let inst = cur.instances();
    if inst.iter().filter(|(_, b)| b == base).count() >= MAX_PER_APP {
        return Err(format!("{base} already has {MAX_PER_APP} copies on this patch: that is the most."));
    }
    if inst.len() >= MAX_TOTAL {
        return Err(format!("This patch already has {MAX_TOTAL} copies: that is the most."));
    }
    // The smallest number nobody uses, in any patch (names are the identity of a copy), and no installed app has.
    (2..).map(|n| clone_name(base, n)).find(|c| !patches.iter().any(|p| p.has(c)) && !installed.iter().any(|m| m.name == *c)).ok_or_else(|| "no free name".into())
}

/// Releases the cables a patch holds on the named apps, keeping their records (the map re-makes them
/// when the apps are back).
pub fn release_links_of(patch: &Patch, names: &[String], apps: &mut [(String, Box<dyn App>)], w: &Wiring) {
    for l in patch.links.iter().rev() {
        if names.iter().any(|n| *n == l.from_app() || *n == l.to_app()) {
            release_link(l, &[], apps, w);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::audio_bus::AudioBus;
    use crate::mixer_bus::MixerBus;
    use crate::modbus::ModBus;
    use crate::note_bus::NoteBus;
    use crate::patch::{Link, PatchBook};
    use crate::registry::manifest_contract_tests::test_context;
    use crate::util::AtomicF32;
    use std::collections::HashSet;
    use std::sync::Arc;

    /// The copy counters are process-wide (`util::instance::copy_count`), so these tests take turns.
    pub(crate) static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub(crate) struct Fx {
        pub host: Host,
        pub apps: Vec<(String, Box<dyn App>)>,
        pub roles: Roles,
        pub w: Wiring,
        pub patches: Vec<Patch>,
        pub engine: ActiveProcessor,
    }

    pub(crate) fn fx(ids: &[&str]) -> Fx {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| if ids.is_empty() { m.id != "oc" } else { ids.contains(&m.id.as_str()) }).collect();
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let w = Wiring { notes: ctx.get::<NoteBus>(), audio: ctx.get::<AudioBus>(), mixer: ctx.get::<MixerBus>(), modbus };
        let registry = Rc::new(Registry::new(ctx));
        let mut apps = registry.build(&manifests);
        let engine = crate::audio::new_engine(Arc::new(AtomicF32::new(1.0)));
        for (_, a) in apps.iter_mut() {
            if let Some(p) = a.audio_processor() {
                engine.add(p);
            }
        }
        let installed: Vec<_> = manifests.iter().filter(|m| registry.implements(m)).cloned().collect();
        let host = Host::new(registry, Arc::clone(&engine), installed);
        Fx { host, apps, roles: Roles::new(manifests), w, patches: vec![Patch::new("t")], engine }
    }

    /// An Input with one MIDI key held (what the shell hands an app that is playing).
    pub(crate) fn held(note: u8) -> Input {
        let mut input = Input::default();
        input.midi_keys.0[note as usize] = 100;
        input
    }

    impl Drop for Fx {
        fn drop(&mut self) {
            // A test that fails half way must not leave its copies marked for the next one.
            let names: Vec<String> = self.host.live.iter().map(|l| l.name.clone()).collect();
            for n in names {
                scope::mark_copy(&n, false);
            }
        }
    }

    impl Fx {
        /// Plays `name` for `blocks` blocks: the note goes in the inbox, the app takes it on its tick (UI
        /// thread, as in the shell), the audio thread renders. Returns (energy, non-finite samples).
        pub fn play(&mut self, name: &str, note: u8, blocks: usize) -> (f32, usize) {
            let i = self.index(name);
            let input = held(note);
            let (mut e, mut bad) = (0.0, 0);
            for _ in 0..blocks {
                self.apps[i].1.tick(&input);
                let (x, b) = self.render(1);
                e += x;
                bad += b;
            }
            (e, bad)
        }
        pub fn add_copies(&mut self, base: &str, n: usize) -> Vec<String> {
            let mut names = Vec::new();
            for _ in 0..n {
                let name = next_name(&self.patches, 0, &self.host.installed, base).expect("a free name");
                self.patches[0].add_copy(base, &name, 10.0, 10.0, Vec::new());
                names.push(name);
            }
            names
        }
        pub fn sync(&mut self, active: usize) -> Report {
            self.host.sync(&mut self.patches, active, &mut self.apps, &mut self.roles, &self.w)
        }
        pub fn snapshot(&self) -> [usize; 12] {
            let (mt, ms) = self.w.modbus.live_counts();
            let (asrc, ascope) = self.w.audio.live_counts();
            let (ni, nsrc, ntap) = self.w.notes.live_counts();
            [mt, ms, asrc, ascope, self.w.mixer.live_len(), ni, nsrc, ntap, self.engine.len(), self.apps.iter().filter(|(n, _)| !n.is_empty()).count(), self.roles.manifests.len(), self.apps.iter().filter(|(n, _)| scope::is_copy(n)).count()]
        }
        pub fn render(&self, blocks: usize) -> (f32, usize) {
            let mut buf = vec![0.0f32; 512];
            let (mut energy, mut bad) = (0.0f32, 0usize);
            for _ in 0..blocks {
                buf.fill(0.0);
                self.engine.process(&mut buf, 2, 48_000.0);
                bad += buf.iter().filter(|x| !x.is_finite()).count();
                energy += buf.iter().map(|x| x * x).sum::<f32>();
            }
            (energy, bad)
        }
        /// Energy of the last block an app put on its audio-bus source (what a cable out of it carries).
        pub fn bus_energy(&self, name: &str) -> f32 {
            let idx = self.w.audio.index_of(name).unwrap_or_else(|| panic!("{name} has no audio source"));
            let buf = self.w.audio.peek(idx).expect("buffer");
            let b = buf.lock().unwrap();
            b.iter().map(|x| x * x).sum()
        }
        pub fn index(&self, name: &str) -> usize {
            self.apps.iter().position(|(n, _)| n == name).unwrap_or_else(|| panic!("{name} is not an app"))
        }
        #[cfg(test)]
        pub fn note_on(&self, name: &str, note: u8) {
            let slot = self.w.notes.instrument_index(name).unwrap_or_else(|| panic!("{name} has no note inbox"));
            self.w.notes.inbox(slot).unwrap().note_on(note, 110);
        }
    }

    fn all_names(w: &Wiring) -> HashSet<String> {
        let mut s: HashSet<String> = HashSet::new();
        s.extend(w.modbus.names());
        s.extend(w.modbus.source_names());
        s.extend(w.audio.names());
        s.extend(w.mixer.names());
        s.extend(w.notes.instruments().into_iter().map(|(_, n, _)| format!("note-in {n}")));
        s.extend(w.notes.sources().into_iter().map(|(n, _, _)| format!("note-out {n}")));
        s.remove("");
        s
    }

    #[test]
    fn what_can_be_copied_is_decided_from_the_manifests() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let f = fx(&[]);
        let by = |id: &str| f.roles.manifests.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id}"));
        for id in ["plaits", "clouds", "rings", "braids"] {
            assert!(copyable(by(id)), "{id} should be copyable: {:?}", why_not(by(id)));
        }
        for id in ["mixer", "cv_tools", "pads", "studio"] {
            assert!(why_not(by(id)).is_some(), "{id} must not be copyable");
        }
        let d = derive(by("plaits"), 2);
        assert_eq!(d.name, "Plaits 2");
        assert!(d.mod_inputs.iter().all(|n| n.contains("Plaits 2")), "{:?}", d.mod_inputs);
        assert!(d.mod_inputs.iter().any(|n| n == "Plaits 2: V/Oct"), "{:?}", d.mod_inputs);
        assert!(d.mod_inputs.iter().any(|n| n == "Plaits 2 Level" || n == "Plaits 2: Level"), "{:?}", d.mod_inputs);
        assert_eq!(d.audio_outputs, vec!["Plaits 2".to_string()]);
        // Print the verdict for every app, so the exclusion list in the docs can be checked against it.
        let mut out: Vec<String> = f.roles.manifests.iter().filter_map(|m| why_not(m).map(|w| format!("{}: {w}", m.id))).collect();
        out.sort();
        eprintln!("NOT COPYABLE ({}):\n{}", out.len(), out.join("\n"));
        eprintln!("COPYABLE: {}", f.roles.manifests.iter().filter(|m| copyable(m)).count());
    }

    #[test]
    fn twenty_plaits_each_wired_unique_independent_finite_and_freed() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = fx(&["plaits", "clouds", "pads", "marbles", "cv_tools", "mixer"]);
        f.patches[0].add("Pads");
        f.patches[0].add("Marbles");
        let pads = f.index("Pads");
        f.apps[pads].1.on_enter();
        // A mod cable builds its source (Marbles) when it is made, so it is part of the "before".
        let marbles = f.index("Marbles");
        f.apps[marbles].1.on_enter();
        f.apps[marbles].1.on_exit();
        let before = f.snapshot();
        let plaits = f.add_copies("Plaits", MAX_PER_APP);
        let clouds = f.add_copies("Clouds", MAX_PER_APP);
        let err = next_name(&f.patches, 0, &f.host.installed, "Plaits").unwrap_err();
        assert!(err.contains("20"), "the refusal says the cap: {err}");
        let rep = f.sync(0);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(rep.spawned.len(), 40, "spawned {:?}", rep.spawned);
        let uniq: HashSet<_> = plaits.iter().chain(&clouds).collect();
        assert_eq!(uniq.len(), 40, "names are unique");
        assert_eq!(plaits[0], "Plaits 2");
        assert_eq!(plaits[19], "Plaits 21");
        // Wire every one: Plaits k -> Clouds k audio, Marbles X1 -> Plaits k Timbre (a source fans out to many
        // dials); Pads has one note route, so it plays one copy at a time (the rest are played through their inboxes).
        f.patches[0].link(Link::Notes { from: "Pads".into(), to: plaits[0].clone() }, &mut f.apps, &f.roles, &f.w).unwrap();
        for k in 0..MAX_PER_APP {
            f.patches[0].link(Link::Mod { source: "Marbles: X1".into(), target: format!("{}: Timbre", plaits[k]), depth: 0.5, lane: 0, invert: false }, &mut f.apps, &f.roles, &f.w).unwrap_or_else(|e| panic!("mod into {}: {e}", plaits[k]));
            f.patches[0].link(Link::Audio { from: plaits[k].clone(), to: clouds[k].clone(), port: 0, out: 0 }, &mut f.apps, &f.roles, &f.w).unwrap_or_else(|e| panic!("audio {} -> {}: {e}", plaits[k], clouds[k]));
        }
        assert_eq!(f.patches[0].links.len(), 41);
        for n in plaits.iter().chain(&clouds) {
            let i = f.index(n);
            f.apps[i].1.on_enter();
        }
        // Silence until somebody plays; then only the copy that was played makes sound.
        let (_, bad0) = f.render(40);
        assert_eq!(bad0, 0);
        let (_, bad1) = f.play(&plaits[3], 52, 60);
        assert_eq!(bad1, 0, "audio is finite");
        let (heard, other) = (f.bus_energy(&plaits[3]), f.bus_energy(&plaits[8]));
        eprintln!("bus energy: played {heard}, not played {other}");
        assert!(heard > 1e-6, "playing a copy puts sound on its own audio source: {heard}");
        assert!(other < heard * 0.01, "a copy nobody played stays quiet: {other} vs {heard}");
        // Each copy has its own parameters: turn one and the next one does not move.
        let (a, b) = (f.index(&plaits[4]), f.index(&plaits[5]));
        let pa = f.apps[a].1.instance_params();
        assert!(!pa.is_empty(), "Plaits copies expose parameters");
        let k = pa.iter().position(|p| p.norm.is_some()).unwrap();
        let before_b = f.apps[b].1.instance_params();
        let mut set = pa.clone();
        set[k].norm = Some(if pa[k].norm.unwrap() > 0.5 { 0.1 } else { 0.9 });
        f.apps[a].1.restore_params(&set);
        assert_ne!(f.apps[a].1.instance_params()[k].norm, pa[k].norm, "the copy took the new value");
        assert_eq!(f.apps[b].1.instance_params(), before_b, "its neighbour did not move");
        // Every note-in slot is distinct, and every name the copies made carries the copy's own name.
        let slots: HashSet<usize> = plaits.iter().map(|n| f.w.notes.instrument_index(n).unwrap()).collect();
        assert_eq!(slots.len(), 20);
        let mid = f.snapshot();
        assert!(mid[0] > before[0] && mid[4] > before[4] && mid[8] > before[8], "buses grew: {before:?} -> {mid:?}");
        // Delete every box: everything is handed back.
        f.patches[0].boxes.retain(|b| b.copy_of.is_none());
        f.patches[0].links.clear();
        let rep = f.sync(0);
        assert_eq!(rep.freed.len(), 40);
        assert_eq!(f.snapshot(), before, "deleting the boxes frees every bus slot, jack, strip, processor and role");
        assert_eq!(f.w.notes.instrument_index("Plaits 2"), None);
        let (after, bad) = f.render(10);
        assert_eq!(bad, 0);
        assert!(after < 1e-6, "nothing is left playing");
    }

    #[test]
    fn leaving_a_patch_frees_the_copies_and_coming_back_makes_them_again_with_their_cables() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = fx(&["plaits", "clouds", "pads", "cv_tools", "mixer"]);
        f.patches[0].add("Pads");
        f.patches.push(Patch::new("other"));
        let pads = f.index("Pads");
        f.apps[pads].1.on_enter();
        let before = f.snapshot();
        let names = f.add_copies("Plaits", 3);
        f.sync(0);
        f.patches[0].link(Link::Notes { from: "Pads".into(), to: names[1].clone() }, &mut f.apps, &f.roles, &f.w).unwrap();
        let live = f.snapshot();
        f.sync(1);
        assert_eq!(f.snapshot(), before, "switching patches discards the live copies");
        assert_eq!(f.patches[0].links.len(), 1, "the cable are still records in the patch");
        let rep = f.sync(0);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(f.snapshot()[..11], live[..11], "and are made again");
        assert!(names.iter().all(|n| f.w.notes.instrument_index(n).is_some()));
    }

    #[test]
    fn parameters_survive_a_save_and_a_load() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("portamax-instances-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut f = fx(&["plaits", "pads", "cv_tools", "mixer"]);
        let names = f.add_copies("Plaits", 2);
        f.sync(0);
        let i = f.index(&names[1]);
        f.apps[i].1.on_enter();
        let p = f.apps[i].1.instance_params();
        let k = p.iter().position(|p| p.norm.is_some_and(|v| v > 0.3 && v < 0.7)).or_else(|| p.iter().position(|p| p.norm.is_some())).unwrap();
        let mut set = p.clone();
        set[k].norm = Some(0.83);
        f.apps[i].1.restore_params(&set);
        let want = f.apps[i].1.instance_params();
        // Closing the patch captures; the file keeps only the box, its place and its parameters.
        f.sync(0);
        f.host.free_all(&mut f.patches, &mut f.apps, &mut f.roles, &f.w);
        let mut book = PatchBook { patches: std::mem::take(&mut f.patches) };
        book.save_in(0, &dir).unwrap();
        let text = std::fs::read_to_string(dir.join(std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().file_name())).unwrap();
        assert!(text.contains("copy_of") && text.contains("Plaits 3"), "{text}");
        // A fresh device loads it.
        let mut g = fx(&["plaits", "pads", "cv_tools", "mixer"]);
        g.patches = PatchBook::load_from(&dir).patches;
        assert_eq!(g.patches[0].instances().len(), 2);
        let rep = g.sync(0);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        let j = g.index(&names[1]);
        g.apps[j].1.on_enter();
        let got = g.apps[j].1.instance_params();
        assert_eq!(got.len(), want.len());
        let (a, b) = (want[k].norm.unwrap(), got[k].norm.unwrap());
        assert!((a - b).abs() < 0.02, "{}: {a} vs {b}", want[k].label);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_caps_refuse_with_a_message() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = fx(&["plaits", "clouds"]);
        f.add_copies("Plaits", MAX_PER_APP);
        let e = next_name(&f.patches, 0, &f.host.installed, "Plaits").unwrap_err();
        assert!(e.contains("Plaits") && e.contains("20"), "{e}");
        let mut g = fx(&["plaits"]);
        for k in 0..MAX_TOTAL {
            g.patches[0].boxes.push(crate::patch::PBox { app: format!("Z {}", k + 2), x: 0.0, y: 0.0, copy_of: Some("Z".into()), params: Vec::new() });
        }
        let e = next_name(&g.patches, 0, &g.host.installed, "Plaits").unwrap_err();
        assert!(e.contains("64"), "{e}");
        let e = next_name(&g.patches, 0, &g.host.installed, "Mixer").unwrap_err();
        assert!(e.contains("not installed") || e.contains("cannot"), "{e}");
    }

    #[test]
    fn a_copy_of_every_copyable_app_names_everything_it_makes_after_itself_and_gives_it_all_back() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = fx(&[]);
        let ids: Vec<String> = f.host.installed.iter().filter(|m| copyable(m)).map(|m| m.name.clone()).collect();
        assert!(ids.len() >= 20, "most apps are copyable: {}", ids.len());
        let base = f.snapshot();
        let mut bad = Vec::new();
        for b in &ids {
            let before = all_names(&f.w);
            let names = f.add_copies(b, 1);
            let rep = f.sync(0);
            if !rep.errors.is_empty() {
                bad.push(format!("{b}: {:?}", rep.errors));
                continue;
            }
            let i = f.index(&names[0]);
            f.apps[i].1.on_enter();
            let _ = f.apps[i].1.instance_params();
            let made: Vec<String> = all_names(&f.w).difference(&before).cloned().collect();
            for n in &made {
                if !n.contains(&names[0]) {
                    bad.push(format!("{b}: {n:?} is not named after {}", names[0]));
                }
            }
            f.patches[0].boxes.retain(|x| x.copy_of.is_none());
            f.sync(0);
            // The live-copy set is process-wide, so other tests' copies move it while this one runs: the snapshot counts
            // only the copies among this world's apps, and the names this test made are checked by name.
            if let Some(n) = names.iter().find(|n| scope::is_copy(n)) {
                bad.push(format!("{b}: {n:?} is still marked as a copy after it was taken away"));
            }
            if f.snapshot() != base {
                bad.push(format!("{b}: not everything was given back {:?} vs {:?}", f.snapshot(), base));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn the_audio_thread_does_not_allocate_in_twenty_copies() {
        use crate::apps::studio::tests::alloc_guard;
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = fx(&["plaits", "pads", "cv_tools", "mixer"]);
        f.patches[0].add("Pads");
        let names = f.add_copies("Plaits", MAX_PER_APP);
        f.sync(0);
        for n in &names {
            f.patches[0].link(Link::Notes { from: "Pads".into(), to: n.clone() }, &mut f.apps, &f.roles, &f.w).unwrap();
            let i = f.index(n);
            f.apps[i].1.on_enter();
        }
        for _ in 0..20 {
            for (k, n) in names.iter().enumerate() {
                let i = f.index(n);
                f.apps[i].1.tick(&held(40 + k as u8));
            }
            f.render(1);
        }
        // What one Plaits costs through the same mix (the original, nothing else).
        let mut solo = fx(&["plaits"]);
        let i = solo.index("Plaits");
        solo.apps[i].1.on_enter();
        solo.play("Plaits", 52, 20);
        let mut sbuf = vec![0.0f32; 512];
        let ((), solo_allocs) = alloc_guard::count(|| {
            for _ in 0..100 {
                sbuf.fill(0.0);
                solo.engine.process(&mut sbuf, 2, 48_000.0);
            }
        });
        eprintln!("ALLOCS per 100 blocks: one Plaits {solo_allocs}");
        let mut buf = vec![0.0f32; 512];
        let ((), allocs) = alloc_guard::count(|| {
            for _ in 0..100 {
                buf.fill(0.0);
                f.engine.process(&mut buf, 2, 48_000.0);
            }
        });
        eprintln!("ALLOCS per 100 blocks: 21 Plaits {allocs}");
        assert!(allocs <= solo_allocs * 21, "copies add no allocation of their own: {allocs} vs 21 x {solo_allocs}");
        // Time it: the numbers go in the work log.
        let t = std::time::Instant::now();
        let blocks = 400;
        for _ in 0..blocks {
            buf.fill(0.0);
            f.engine.process(&mut buf, 2, 48_000.0);
        }
        let per = t.elapsed().as_secs_f64() / blocks as f64;
        let budget = 256.0 / 48_000.0;
        eprintln!("20 PLAITS: {:.1} us per 256-frame block = {:.1}% of real time (one core)", per * 1e6, per / budget * 100.0);
    }

    /// The text before the first inline test module (`#[cfg(test)]` followed by `mod name {`): a bare
    /// `#[cfg(test)] mod tests;` line only declares a file and cuts nothing.
    fn non_test_part(text: &str) -> &str {
        let mut from = 0;
        while let Some(i) = text[from..].find("#[cfg(test)]") {
            let at = from + i;
            let rest = text[at + 12..].trim_start();
            if rest.starts_with("mod ") && rest.lines().next().is_some_and(|l| l.contains('{')) {
                return &text[..at];
            }
            from = at + 12;
        }
        text
    }

    /// Every app source file that writes files must be either excluded from copying or use the play kit's
    /// per-copy folders: this finds the ones that would share a file with their original.
    #[test]
    fn every_app_that_writes_its_own_files_keeps_them_per_copy() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/apps"));
        let mut found = Vec::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            let (stem, text) = if p.is_dir() {
                let mut t = String::new();
                for s in std::fs::read_dir(&p).unwrap().flatten() {
                    if s.path().extension().is_some_and(|x| x == "rs") && !s.file_name().to_string_lossy().contains("test") {
                        let text = std::fs::read_to_string(s.path()).unwrap_or_default();
                        t += non_test_part(&text);
                        t.push('\n');
                    }
                }
                (p.file_name().unwrap().to_string_lossy().to_string(), t)
            } else if p.extension().is_some_and(|x| x == "rs") {
                (p.file_stem().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(&p).unwrap())
            } else {
                continue;
            };
            let body = non_test_part(&text);
            let writes = ["fs::write(", "File::create(", "OpenOptions", "fs::create_dir", "fs::rename(", "save_json", "std::fs::copy("].iter().any(|w| body.contains(w));
            if writes && !body.contains("save_key(") && !SHARES_BY_DESIGN.contains(&stem.as_str()) {
                found.push(stem);
            }
        }
        found.sort();
        eprintln!("SOURCE FILES THAT WRITE FILES: {found:?}");
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let mut shared = Vec::new();
        for stem in &found {
            for m in manifests.iter().filter(|m| m.module() == stem || m.id == *stem) {
                if copyable(m) {
                    shared.push(m.id.clone());
                }
            }
        }
        shared.sort();
        shared.dedup();
        eprintln!("COPYABLE APPS WHOSE SOURCE WRITES FILES: {shared:?}");
        assert!(shared.is_empty(), "these would share their files with the original: {shared:?}");
    }
}
