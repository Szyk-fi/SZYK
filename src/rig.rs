//! A Rig: one voice, the movers that push it, and the effects after it, on
//! one screen. The device's buses already carry everything (notes on the
//! NoteBus, CV on the ModBus, audio on the AudioBus into the Mixer); a Rig
//! is the picture of one signal path through them, and `apply` makes the
//! picture true -- it builds the apps, points each at the next, and starts
//! the movers. Apps still run on their own from the Apps list; a Rig is
//! the idiot-proof door, not a cage.
//!
//! Rigs are JSON: presets in `rigs/` (shipped), yours in `saves/rigs/`.

use crate::app::{App, CvLaneSpec};
use crate::audio_bus::AudioBus;
use crate::manifest::AppManifest;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::NoteBus;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Something that pushes the voice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mover {
    /// An app that plays notes into the voice (Marbles, Turing Machine...).
    Notes { app: String },
    /// A CV Tools lane that moves one of the rig's dials.
    Dial {
        lane: usize,
        shape: String,
        clock: String,
        /// A ModBus input, "App: Param".
        target: String,
        depth: f32,
    },
    /// A CV Tools lane following the voice's audio into a dial.
    Audio { lane: usize, target: String, depth: f32 },
}

impl Mover {
    /// One line for the Rig screen: what it is and where it goes.
    pub fn summary(&self) -> String {
        match self {
            Mover::Notes { app } => format!("{app} \u{2192} notes"),
            Mover::Dial { shape, clock, target, depth, .. } => format!("{shape} {clock} \u{2192} {target} \u{B7} {:.0}%", depth * 100.0),
            Mover::Audio { target, depth, .. } => format!("audio \u{2192} {target} \u{B7} {:.0}%", depth * 100.0),
        }
    }
    pub fn app(&self) -> &str {
        match self {
            Mover::Notes { app } => app,
            Mover::Dial { .. } | Mover::Audio { .. } => CV_TOOLS,
        }
    }
    pub fn kind_name(&self) -> &'static str {
        match self {
            Mover::Notes { .. } => "NOTES",
            Mover::Dial { .. } => "LFO",
            Mover::Audio { .. } => "FOLLOW",
        }
    }
}

pub const CV_TOOLS: &str = "CV Tools";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rig {
    pub name: String,
    /// The one voice (an app with `notes_in`); None while a new rig is
    /// being made.
    #[serde(default)]
    pub voice: Option<String>,
    /// Effects after the voice, in order.
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub movers: Vec<Mover>,
    /// A shipped preset (read-only; "Save" makes a copy of yours).
    #[serde(skip)]
    pub preset: bool,
    #[serde(skip)]
    pub path: Option<PathBuf>,
}

impl Rig {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), voice: None, effects: Vec::new(), movers: Vec::new(), preset: false, path: None }
    }

    /// Every app the rig uses, voice first.
    pub fn apps(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(v) = &self.voice {
            out.push(v.clone());
        }
        out.extend(self.effects.iter().cloned());
        for m in &self.movers {
            let a = m.app().to_string();
            if !out.contains(&a) {
                out.push(a);
            }
        }
        out
    }

    /// "Marbles → Rings → Clouds → Umbra"
    pub fn chain_text(&self) -> String {
        let mut parts: Vec<String> = self.movers.iter().filter_map(|m| match m { Mover::Notes { app } => Some(app.clone()), _ => None }).collect();
        parts.extend(self.voice.iter().cloned());
        parts.extend(self.effects.iter().cloned());
        parts.join(" \u{2192} ")
    }

    /// The next free CV lane in this rig.
    pub fn free_lane(&self) -> usize {
        let used: Vec<usize> = self.movers.iter().filter_map(|m| match m { Mover::Dial { lane, .. } | Mover::Audio { lane, .. } => Some(*lane), _ => None }).collect();
        (0..64).find(|l| !used.contains(l)).unwrap_or(0)
    }

    fn slug(&self) -> String {
        let s: String = self.name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        let s = s.trim_matches('-').to_string();
        if s.is_empty() { "rig".into() } else { s }
    }
}

/// Where rigs live.
pub fn saves_dir() -> PathBuf {
    std::env::var_os("PORTAMAX_SAVES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves")))
        .join("rigs")
}

pub fn presets_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/rigs"))
}

/// Every rig the device knows: yours first, then the presets.
pub struct RigBook {
    pub rigs: Vec<Rig>,
}

impl RigBook {
    pub fn load() -> Self {
        Self::load_from(&saves_dir(), &presets_dir())
    }

    pub fn load_from(saves: &std::path::Path, presets: &std::path::Path) -> Self {
        let mut rigs = Vec::new();
        for (dir, preset) in [(saves, false), (presets, true)] {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
            paths.sort();
            for path in paths {
                let Ok(text) = std::fs::read_to_string(&path) else { continue };
                if let Ok(mut rig) = serde_json::from_str::<Rig>(&text) {
                    rig.preset = preset;
                    rig.path = Some(path);
                    rigs.push(rig);
                }
            }
        }
        Self { rigs }
    }

    /// Saves `rig` as yours (a preset saved becomes a copy of yours) and
    /// returns its index.
    pub fn save(&mut self, mut rig: Rig) -> std::io::Result<usize> {
        let dir = saves_dir();
        std::fs::create_dir_all(&dir)?;
        rig.preset = false;
        let path = dir.join(format!("{}.json", rig.slug()));
        std::fs::write(&path, serde_json::to_string_pretty(&rig)?)?;
        rig.path = Some(path.clone());
        if let Some(i) = self.rigs.iter().position(|r| r.path.as_ref() == Some(&path)) {
            self.rigs[i] = rig;
            Ok(i)
        } else {
            self.rigs.insert(0, rig);
            Ok(0)
        }
    }
}

/// The roles apps can take in a rig, read from the manifests.
pub struct Roles {
    pub manifests: Vec<AppManifest>,
}

impl Roles {
    pub fn new(manifests: Vec<AppManifest>) -> Self {
        Self { manifests }
    }
    fn by_name(&self, name: &str) -> Option<&AppManifest> {
        self.manifests.iter().find(|m| m.name == name)
    }
    pub fn id_of(&self, name: &str) -> Option<&str> {
        self.by_name(name).map(|m| m.id.as_str())
    }
    /// Apps that take notes and make sound.
    pub fn voices(&self) -> Vec<String> {
        self.manifests.iter().filter(|m| m.notes_in && !m.audio_outputs.is_empty()).map(|m| m.name.clone()).collect()
    }
    /// Apps that take audio in and give it back.
    pub fn effects(&self) -> Vec<String> {
        self.manifests.iter().filter(|m| m.category == "effect" && !m.audio_outputs.is_empty()).map(|m| m.name.clone()).collect()
    }
    /// Apps that play notes into something else.
    pub fn note_sources(&self) -> Vec<String> {
        self.manifests.iter().filter(|m| !m.note_outputs.is_empty() && m.name != "Keyboard").map(|m| m.name.clone()).collect()
    }
    /// The ModBus inputs of one app, "App: Param".
    pub fn mod_inputs(&self, app: &str) -> Vec<String> {
        self.by_name(app).map(|m| m.mod_inputs.clone()).unwrap_or_default()
    }
    pub fn description(&self, app: &str) -> String {
        self.by_name(app).map(|m| m.description.clone()).unwrap_or_default()
    }
}

/// The buses a rig is wired through.
pub struct Wiring {
    pub notes: Arc<NoteBus>,
    pub audio: Arc<AudioBus>,
    pub mixer: Arc<MixerBus>,
    pub modbus: Arc<ModBus>,
}

/// The audio source an app publishes: its own name, or its first named
/// output ("Natural Gate: Ch1").
pub fn audio_index(audio: &AudioBus, app: &str) -> Option<usize> {
    let names = audio.names();
    names.iter().position(|n| n == app).or_else(|| names.iter().position(|n| n.starts_with(app) && n[app.len()..].starts_with([':', ' '])))
}

pub fn mixer_index(mixer: &MixerBus, app: &str) -> Option<usize> {
    mixer.names().iter().position(|n| n == app)
}

/// Makes the rig true on the device: builds its apps, chains the audio,
/// routes the notes, sets the lanes, starts the movers. Returns what could
/// not be done, in words for the screen.
pub fn apply(rig: &Rig, apps: &mut [(String, Box<dyn App>)], roles: &Roles, w: &Wiring) -> Vec<String> {
    let mut problems = Vec::new();
    let names: Vec<String> = apps.iter().map(|(n, _)| n.clone()).collect();
    let index = |name: &str| names.iter().position(|n| n == name);
    let Some(voice) = rig.voice.as_deref() else {
        return vec!["no voice yet".into()];
    };
    let Some(voice_idx) = index(voice) else {
        return vec![format!("{voice} is not on this device")];
    };
    // Build the voice (a LazyApp builds on its first enter).
    apps[voice_idx].1.on_enter();
    apps[voice_idx].1.on_exit();

    // Everything in the rig that was muted by an earlier chain is heard again.
    for name in rig.apps() {
        if let Some(i) = mixer_index(&w.mixer, &name) {
            if let Some(level) = w.mixer.level(i) {
                if level.get() == 0.0 {
                    level.set(1.0);
                }
            }
        }
    }

    // The audio chain: voice -> effect 1 -> effect 2 ... Each stage listens to
    // the one before and the one before goes quiet in the mixer, so the
    // chain is an insert, not a parallel wash.
    let mut prev = voice.to_string();
    for effect in &rig.effects {
        let Some(e_idx) = index(effect) else {
            problems.push(format!("{effect} is not on this device"));
            continue;
        };
        let Some(src) = audio_index(&w.audio, &prev) else {
            problems.push(format!("{prev} has no audio output"));
            continue;
        };
        apps[e_idx].1.on_enter();
        apps[e_idx].1.on_exit();
        if !apps[e_idx].1.set_audio_input(0, Some(src)) {
            problems.push(format!("{effect} cannot take an input"));
            continue;
        }
        if let Some(mi) = mixer_index(&w.mixer, &prev) {
            if let Some(level) = w.mixer.level(mi) {
                level.set(0.0);
            }
        }
        prev = effect.clone();
    }

    // The movers.
    let voice_slot = w.notes.instrument_index(voice);
    for mover in &rig.movers {
        match mover {
            Mover::Notes { app } => {
                let Some(m_idx) = index(app) else {
                    problems.push(format!("{app} is not on this device"));
                    continue;
                };
                let Some(slot) = voice_slot else {
                    problems.push(format!("{voice} does not take notes"));
                    continue;
                };
                // Build first: a source without its own voices resets its
                // route to None the first time it is built.
                apps[m_idx].1.on_enter();
                apps[m_idx].1.on_exit();
                let id = roles.id_of(app).unwrap_or("");
                let mut routed = false;
                for (name, owner, route) in w.notes.sources() {
                    if owner == id || name == *app || name.starts_with(&format!("{app} ")) {
                        route.store(slot, Ordering::Relaxed);
                        routed = true;
                    }
                }
                if !routed {
                    problems.push(format!("{app} has no note output"));
                }
                if apps[m_idx].1.running() == Some(false) {
                    apps[m_idx].1.toggle_running();
                }
            }
            Mover::Dial { lane, shape, clock, target, depth } => {
                let Some(cv_idx) = index(CV_TOOLS) else {
                    problems.push("CV Tools is not on this device".into());
                    continue;
                };
                let Some(t) = w.modbus.index_of(target) else {
                    problems.push(format!("{target} is not a dial"));
                    continue;
                };
                let spec = CvLaneSpec { shape: shape.clone(), clock: clock.clone(), target: t, level: *depth, follow: None, from: None, invert: false };
                if !apps[cv_idx].1.set_cv_lane(*lane, &spec) {
                    problems.push(format!("lane {} could not be set", lane + 1));
                }
            }
            Mover::Audio { lane, target, depth } => {
                let Some(cv_idx) = index(CV_TOOLS) else {
                    problems.push("CV Tools is not on this device".into());
                    continue;
                };
                let (Some(t), Some(follow)) = (w.modbus.index_of(target), audio_index(&w.audio, voice)) else {
                    problems.push(format!("{target} cannot follow {voice}"));
                    continue;
                };
                let spec = CvLaneSpec { shape: "Follower".into(), clock: "x1".into(), target: t, level: *depth, follow: Some(follow), from: None, invert: false };
                if !apps[cv_idx].1.set_cv_lane(*lane, &spec) {
                    problems.push(format!("lane {} could not be set", lane + 1));
                }
            }
        }
    }
    problems
}

/// Undoes `apply`: the effects let go of their inputs, every stage is heard
/// in the mixer again, the note movers stop. The voice is an ordinary app
/// again, so opening it from the Apps list sounds as it should.
pub fn release(rig: &Rig, apps: &mut [(String, Box<dyn App>)], w: &Wiring) {
    stop(rig, apps);
    for effect in &rig.effects {
        if let Some(i) = apps.iter().position(|(n, _)| n == effect) {
            apps[i].1.set_audio_input(0, None);
        }
    }
    for name in rig.apps() {
        if let Some(i) = mixer_index(&w.mixer, &name) {
            if let Some(level) = w.mixer.level(i) {
                if level.get() == 0.0 {
                    level.set(1.0);
                }
            }
        }
    }
}

/// Stops the rig's movers (the voice and effects keep their sound).
pub fn stop(rig: &Rig, apps: &mut [(String, Box<dyn App>)]) {
    for mover in &rig.movers {
        if let Mover::Notes { app } = mover {
            if let Some(i) = apps.iter().position(|(n, _)| n == app) {
                if apps[i].1.running() == Some(true) {
                    apps[i].1.toggle_running();
                }
            }
        }
    }
}

/// Whether the rig's note movers are running.
pub fn running(rig: &Rig, apps: &[(String, Box<dyn App>)]) -> bool {
    rig.movers.iter().any(|m| matches!(m, Mover::Notes { app } if apps.iter().any(|(n, a)| n == app && a.running() == Some(true))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Registry;

    fn device() -> (Vec<(String, Box<dyn App>)>, Roles, Wiring) {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| ["rings", "marbles", "clouds", "black_hole", "cv_tools", "mixer"].contains(&m.id.as_str())).collect();
        let ctx = crate::registry::manifest_contract_tests::test_context(Arc::new(ModBus::new()));
        let w = Wiring { notes: ctx.get::<NoteBus>(), audio: ctx.get::<AudioBus>(), mixer: ctx.get::<MixerBus>(), modbus: ctx.get::<ModBus>() };
        let roles = Roles::new(manifests.clone());
        let apps = Registry::new(ctx).build(&manifests);
        (apps, roles, w)
    }

    fn plucked() -> Rig {
        Rig {
            name: "Plucked Marbles".into(),
            voice: Some("Rings".into()),
            effects: vec!["Clouds".into(), "Umbra".into()],
            movers: vec![
                Mover::Notes { app: "Marbles".into() },
                Mover::Dial { lane: 0, shape: "Sine".into(), clock: "/2".into(), target: "Rings: Position".into(), depth: 0.3 },
            ],
            preset: false,
            path: None,
        }
    }

    #[test]
    fn roles_come_from_the_manifests() {
        let (_, roles, _) = device();
        assert_eq!(roles.voices(), vec!["Rings".to_string()]);
        let mut fx = roles.effects(); fx.sort(); assert_eq!(fx, vec!["Clouds".to_string(), "Umbra".to_string()]);
        assert_eq!(roles.note_sources(), vec!["Marbles".to_string()]);
        assert!(roles.mod_inputs("Rings").iter().any(|m| m == "Rings: Position"));
    }

    #[test]
    fn applying_a_rig_chains_the_audio_routes_the_notes_and_sets_the_lane() {
        let (mut apps, roles, w) = device();
        let rig = plucked();
        let problems = apply(&rig, &mut apps, &roles, &w);
        assert!(problems.is_empty(), "{problems:?}");
        // Marbles plays Rings.
        let slot = w.notes.instrument_index("Rings").unwrap();
        let (_, _, route) = w.notes.sources().into_iter().find(|(n, _, _)| n == "Marbles").unwrap();
        assert_eq!(route.load(Ordering::Relaxed), slot);
        assert_eq!(apps.iter().find(|(n, _)| n == "Marbles").unwrap().1.running(), Some(true), "the mover runs");
        // Rings -> Clouds -> Umbra, the earlier stages quiet in the mixer.
        let rings = w.audio.index_of("Rings").unwrap();
        let clouds = w.audio.index_of("Clouds").unwrap();
        let names = w.mixer.names();
        let level = |n: &str| w.mixer.level(names.iter().position(|x| x == n).unwrap()).unwrap().get();
        assert_eq!(level("Rings"), 0.0);
        assert_eq!(level("Clouds"), 0.0);
        assert!(level("Umbra") > 0.0, "the last stage is what you hear");
        let c = apps.iter().position(|(n, _)| n == "Clouds").unwrap();
        assert!(apps[c].1.controller_settings().unwrap().iter().any(|s| s.label == "Mixer / Input" && s.value == "Rings"), "{:?}", apps[c].1.controller_settings());
        let u = apps.iter().position(|(n, _)| n == "Umbra").unwrap();
        assert!(apps[u].1.controller_settings().unwrap().iter().any(|s| s.value == "Clouds"), "Umbra listens to Clouds");
        let _ = (rings, clouds);
        // The lane is set and aimed at Rings' position.
        let cv = apps.iter().position(|(n, _)| n == "CV Tools").unwrap();
        let rows = apps[cv].1.controller_settings().unwrap();
        assert!(rows.iter().any(|s| s.label == "Lane 1 / Target Input" && s.value == "Position"), "{:?}", rows.iter().filter(|s| s.label.starts_with("Lane 1")).collect::<Vec<_>>());
        // Applying again does not pile up: the chain is the same.
        let problems = apply(&rig, &mut apps, &roles, &w);
        assert!(problems.is_empty());
        assert_eq!(level("Rings"), 0.0);
        assert!(level("Umbra") > 0.0);
        // Stop and the mover stops; the chain stays.
        stop(&rig, &mut apps);
        assert!(!running(&rig, &apps));
        // Release and the voice is heard on its own again, the effects let go.
        release(&rig, &mut apps, &w);
        assert_eq!(level("Rings"), 1.0);
        assert_eq!(level("Clouds"), 1.0);
        assert!(apps[c].1.controller_settings().unwrap().iter().any(|s| s.label == "Mixer / Input" && s.value != "Rings"), "Clouds let go of Rings");
    }

    #[test]
    fn a_rig_names_what_it_cannot_do_instead_of_failing_quietly() {
        let (mut apps, roles, w) = device();
        let mut rig = plucked();
        rig.effects.push("Beads".into());
        rig.movers.push(Mover::Dial { lane: 1, shape: "Sine".into(), clock: "x1".into(), target: "Rings: Nope".into(), depth: 0.5 });
        let problems = apply(&rig, &mut apps, &roles, &w);
        assert_eq!(problems, vec!["Beads is not on this device".to_string(), "Rings: Nope is not a dial".to_string()]);
    }

    #[test]
    fn rigs_save_and_load_as_json_yours_before_the_presets() {
        let dir = std::env::temp_dir().join(format!("portamax-rigs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let saves = dir.join("saves");
        let presets = dir.join("presets");
        std::fs::create_dir_all(&presets).unwrap();
        std::fs::write(presets.join("a.json"), serde_json::to_string(&plucked()).unwrap()).unwrap();
        let book = RigBook::load_from(&saves, &presets);
        assert_eq!(book.rigs.len(), 1);
        assert!(book.rigs[0].preset);
        assert_eq!(book.rigs[0].chain_text(), "Marbles \u{2192} Rings \u{2192} Clouds \u{2192} Umbra");
        assert_eq!(plucked().free_lane(), 1);
        let text = serde_json::to_string(&plucked()).unwrap();
        let back: Rig = serde_json::from_str(&text).unwrap();
        assert_eq!(back.movers, plucked().movers);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod preset_tests {
    use super::*;

    /// Lists, for every app, the parameters its menu shows that have no input on the mod bus.
    #[test]
    #[ignore]
    fn audit_unmodulatable_parameters() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let ctx = crate::registry::manifest_contract_tests::test_context(Arc::new(ModBus::new()));
        let modbus = ctx.get::<ModBus>();
        let mut apps = crate::registry::Registry::new(ctx).build(&manifests);
        let names: Vec<String> = modbus.names().iter().map(|n| n.to_lowercase()).collect();
        for (name, app) in apps.iter_mut() {
            app.on_enter();
            let rows = app.slint_rows();
            let dials: Vec<String> = match app.slint_extra() { crate::app::SlintExtra::Rove(r) => r.dials.iter().map(|d| d.label.clone()).collect(), _ => Vec::new() };
            let dm: Vec<&String> = dials.iter().filter(|l| !names.contains(&format!("{name}: {l}").to_lowercase())).collect();
            println!("AUDITDIALS {name}: {} dials, no input: {:?}", dials.len(), dm);
            let missing: Vec<String> = rows.iter().filter(|(_, v, g)| !*g && !v.is_empty()).filter(|(l, _, _)| !names.contains(&format!("{name}: {l}").to_lowercase())).map(|(l, v, _)| format!("{l} [{v}]")).collect();
            let have = rows.iter().filter(|(l, _, g)| !*g && names.contains(&format!("{name}: {l}").to_lowercase())).count();
            println!("AUDIT {name}: {have} modulatable, {} not: {}", missing.len(), missing.join(" | "));
        }
    }

    /// Every preset, and every saved rig, applies on the whole device
    /// without a panic (a panic in the shell's timer silently stops it).
    #[test]
    fn every_rig_applies_on_the_whole_device() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let roles = Roles::new(manifests.clone());
        let ctx = crate::registry::manifest_contract_tests::test_context(Arc::new(ModBus::new()));
        let w = Wiring { notes: ctx.get::<NoteBus>(), audio: ctx.get::<AudioBus>(), mixer: ctx.get::<MixerBus>(), modbus: ctx.get::<ModBus>() };
        let mut apps = crate::registry::Registry::new(ctx).build(&manifests);
        let book = RigBook::load();
        for rig in &book.rigs {
            let problems = apply(rig, &mut apps, &roles, &w);
            assert!(problems.is_empty(), "{}: {problems:?}", rig.name);
            release(rig, &mut apps, &w);
        }
    }

    /// Every shipped preset names apps and dials that exist on the device.
    #[test]
    fn the_shipped_presets_are_all_buildable() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let roles = Roles::new(manifests.clone());
        let book = RigBook::load_from(std::path::Path::new("/nonexistent"), &presets_dir());
        assert!(book.rigs.len() >= 5);
        for rig in &book.rigs {
            let voice = rig.voice.as_deref().expect("a preset has a voice");
            assert!(roles.voices().iter().any(|v| v == voice), "{}: {voice} is not a voice", rig.name);
            for e in &rig.effects {
                assert!(roles.effects().iter().any(|v| v == e), "{}: {e} is not an effect", rig.name);
            }
            for m in &rig.movers {
                match m {
                    Mover::Notes { app } => assert!(roles.note_sources().iter().any(|v| v == app), "{}: {app} plays no notes", rig.name),
                    Mover::Dial { target, .. } | Mover::Audio { target, .. } => {
                        assert!(manifests.iter().any(|mf| mf.mod_inputs.iter().any(|i| i == target)), "{}: {target} is not a dial", rig.name)
                    }
                }
            }
        }
    }
}
