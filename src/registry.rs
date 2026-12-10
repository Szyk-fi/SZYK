//! Maps an app manifest's `id` to the Rust code that implements it.
//!
//! Manifests on disk (see manifest.rs) are real, loaded data — the app
//! list, names, and menu order all come from `apps/`, not a hardcoded Vec.
//! What's *not* dynamic is the code behind each `id`: that's still a
//! built-in Rust type. True load-from-disk code (native plugins via
//! `libloading`, or a WASM/bytecode runtime) is a much bigger, riskier
//! undertaking than this needs, and it wouldn't even carry over to the
//! real STM32N6 firmware, which will load apps some other way entirely.

use crate::app::{App, AppContext, AppFactory};
#[path = "app_runtime.rs"]
mod runtime;
#[cfg(test)]
#[path = "port_audit.rs"]
mod port_audit;
use crate::audio_bus::AudioBus;
use crate::manifest::AppManifest;
use crate::modbus::ModBus;
use crate::note_bus::NoteBus;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::rc::Rc;

type Constructor = Rc<dyn Fn() -> Box<dyn App>>;

pub struct Registry {
    ctx: AppContext,
    factories: HashMap<String, AppFactory>,
    audio_bus: Arc<AudioBus>,
    modbus: Arc<ModBus>,
    notes: Arc<NoteBus>,
}

/// Apps whose bus reads make their source "consumed" (docs/AUDIO_PATHS.md): every `effect`, plus the two instruments that
/// take an audio exciter / resonator input (Elements, Rings). Anything else that reads the bus (Tuner, Analyzer, Studio,
/// CV followers) only listens.
/// What opening an instrument that also processes an input says when nothing is patched: `None` for an effect (the
/// default "no input" notice), `Some("")` where the internal source is the normal case (Elements, Rings), a sentence
/// where the pads need explaining (Starlab).
fn hybrid_notice(m: &AppManifest) -> Option<&'static str> {
    if m.category == "effect" { return None; }
    Some(match m.id.as_str() {
        "starlab" => "NO INPUT PATCHED: PADS PLAY THE STRING. PICK A SOURCE (TEST TONE) FOR THE REVERB",
        _ => "",
    })
}

pub(crate) fn is_processor(m: &AppManifest) -> bool {
    m.category == "effect" || matches!(m.id.as_str(), "elements" | "rings" | "starlab" | "encore" | "scribble")
}

impl Registry {
    /// `ctx` carries every shared service apps are built from. It must
    /// provide the three buses (AudioBus, ModBus, NoteBus); anything else
    /// is between the host and the apps that ask for it.
    pub fn new(ctx: AppContext) -> Self {
        // The user's stop-sound choices (stop on leave, pins) live in saves/sound.json; tests keep them in memory only.
        if !cfg!(test) {
            if let Some(bus) = ctx.try_get::<AudioBus>() {
                let saves = crate::util::saves_dir();
                bus.sound().persist_to(saves.join("sound.json"));
            }
        }
        Self::with_factories(ctx, crate::apps::FACTORIES)
    }

    pub fn with_factories(ctx: AppContext, factories: &[(&str, AppFactory)]) -> Self {
        let audio_bus = ctx.get::<AudioBus>();
        let modbus = ctx.get::<ModBus>();
        let notes = ctx.try_get::<NoteBus>().unwrap_or_else(|| Arc::new(NoteBus::new()));
        Self { ctx, factories: factories.iter().map(|(k, f)| (k.to_string(), *f)).collect(), audio_bus, modbus, notes }
    }

    /// The bus source an effect hears when nothing is patched into it (`audio_bus::TEST_TONE`): registered the first time an
    /// effect is built, then the same source for every effect.
    fn test_tone(&self) -> Arc<std::sync::Mutex<Vec<f32>>> {
        self.audio_bus.register(crate::audio_bus::TEST_TONE)
    }

    /// Whether this build has code for a manifest.
    pub fn implements(&self, m: &AppManifest) -> bool {
        self.factories.contains_key(m.module())
    }

    fn constructor(&self, m: &AppManifest) -> Option<Constructor> {
        let factory = *self.factories.get(m.module())?;
        let mut ctx = self.ctx.clone();
        ctx.provide_named("manifest", Arc::new(m.clone()));
        let id = m.id.clone();
        Some(Rc::new(move || factory(&ctx, &id)))
    }

    /// Puts everything `m` offers other apps on the buses (see `build`).
    fn declare(&self, m: &AppManifest) {
        if let Some(tag) = &m.studio_tag {
            crate::apps::studio::wide::set_tag(&m.id, tag);
        }
        for name in &m.audio_outputs {
            self.audio_bus.declare(&m.id, name);
        }
        for name in &m.mod_inputs {
            self.modbus.declare(&m.id, name);
        }
        for name in &m.mod_outputs {
            self.modbus.declare_source(&m.id, name);
        }
        if let Some(client) = &m.grid_client {
            crate::apps::grid_kit::grid().declare(&m.id, client);
        }
        if m.notes_in {
            self.notes.declare_instrument(&m.id, &m.name);
        }
        for name in &m.note_outputs {
            self.notes.declare_source(&m.id, name);
        }
    }

    /// Builds copy `n` (2, 3, ...) of the installed app `base` at run time: the same code, its own state, and
    /// every port, bus and Mixer name its own ("Plaits 2: V/Oct", "Mixer: Plaits 2 Level"). Returns the
    /// manifest derived for it and the app (a `LazyApp`: the app itself is built when something needs it,
    /// so an unwired copy does no work). UI thread; the caller adds the audio processor to the mix.
    pub fn build_clone(&self, base: &AppManifest, n: usize) -> Result<(AppManifest, Box<dyn App>), String> {
        let factory = *self.factories.get(base.module()).ok_or_else(|| format!("no implementation for '{}'", base.name))?;
        let derived = crate::instances::derive(base, n);
        self.declare(&derived);
        let inbox = if derived.notes_in { self.notes.instrument_index(&derived.name).map(|i| self.notes.inbox_ref(i)) } else { None };
        let mut ctx = self.ctx.clone();
        ctx.provide_named("manifest", Arc::new(base.clone()));
        let (bases, owner, full, base_id) = (crate::instances::bases_of(base, n), derived.id.clone(), derived.name.clone(), base.id.clone());
        let make: Constructor = Rc::new(move || {
            // The constructor registers "Plaits: Harmonics" and friends; in this scope they become "Plaits 2: ...".
            let _scope = crate::util::instance::enter(bases.clone(), &owner, &full, n);
            let app = factory(&ctx, &base_id);
            let shared = crate::util::instance::take_unrenamed();
            if !shared.is_empty() {
                eprintln!("instances: {full} registered names it would share with the original: {shared:?}");
            }
            app
        });
        let mut app = runtime::LazyApp::new(derived.id.clone(), make, Arc::clone(&self.audio_bus)).with_modbus(Arc::clone(&self.modbus)).with_notes(Arc::clone(&self.notes), inbox).with_scope(&derived.name).with_audio_in(derived.audio_in).with_processor(is_processor(&derived));
        if derived.audio_in && is_processor(&derived) { let buf = self.test_tone(); app = app.with_test_tone(buf).with_hybrid(hybrid_notice(&derived)); }
        if let Some(link) = self.ctx.try_get::<crate::studio_link::StudioLink>() {
            app = app.with_studio(link);
        }
        Ok((derived, Box::new(app) as Box<dyn App>))
    }

    /// Builds the launcher's app list from discovered manifests, in the
    /// order given. A manifest with no matching implementation is skipped
    /// with a warning rather than panicking the whole OS, and nothing about
    /// one app (its outputs, inputs, notes) depends on any other being
    /// installed.
    pub fn build(&self, manifests: &[AppManifest]) -> Vec<(String, Box<dyn App>)> {
        let installed: Vec<&AppManifest> = manifests.iter().filter(|m| self.implements(m)).collect();
        // Everything an installed app offers other apps, declared before
        // any app exists, so every picker lists it and using it wakes the
        // app (see modbus.rs, audio_bus.rs, note_bus.rs).
        for m in &installed {
            self.declare(m);
        }
        let mut seen = HashSet::new();
        manifests
            .iter()
            .filter(|m| {
                if seen.insert(m.id.clone()) { true } else {
                    eprintln!("apps: duplicate id '{}' skipped", m.id); false
                }
            })
            .filter_map(|m| match self.constructor(m) {
                Some(make) => {
                    let inbox = if m.notes_in { self.notes.instrument_index(&m.name).map(|i| self.notes.inbox_ref(i)) } else { None };
                    let mut app = runtime::LazyApp::new(m.id.clone(), make, Arc::clone(&self.audio_bus)).with_modbus(Arc::clone(&self.modbus)).with_notes(Arc::clone(&self.notes), inbox).with_scope(&m.name).with_audio_in(m.audio_in).with_processor(is_processor(m));
                    if m.audio_in && is_processor(m) { let buf = self.test_tone(); app = app.with_test_tone(buf).with_hybrid(hybrid_notice(m)); }
                    if m.grid_client.is_some() {
                        app = app.with_grid();
                    }
                    if let Some(link) = self.ctx.try_get::<crate::studio_link::StudioLink>() {
                        app = app.with_studio(link);
                    }
                    Some((m.name.clone(), Box::new(app) as Box<dyn App>))
                }
                None => {
                    eprintln!("apps: no implementation for '{}' (module '{}')", m.id, m.module());
                    None
                }
            })
            .collect()
    }
}

/// The services the OS provides apps, in one place for the device binary,
/// the GUI and tests.
#[allow(clippy::too_many_arguments)]
pub fn standard_context(
    cutoff: Arc<crate::util::AtomicF32>,
    devices: Arc<crate::audio_devices::AudioDeviceState>,
    sensitivity: Arc<crate::util::AtomicF32>,
    nav_speed: Arc<crate::util::AtomicF32>,
    modbus: Arc<ModBus>,
    audio_bus: Arc<AudioBus>,
    master_volume: Arc<crate::util::AtomicF32>,
    mixer_bus: Arc<crate::mixer_bus::MixerBus>,
    show_cpu: Arc<std::sync::atomic::AtomicBool>,
    midi_map: Arc<crate::midi_map::MidiMap>,
    accent: Arc<crate::theme::ThemeColor>,
    background: Arc<crate::theme::ThemeColor>,
    notes: Arc<NoteBus>,
) -> AppContext {
    let mut ctx = AppContext::new();
    ctx.provide(devices).provide(modbus).provide(audio_bus).provide(mixer_bus).provide(midi_map).provide(notes);
    ctx.provide(Arc::new(crate::studio_link::StudioLink::new()));
    // The player's hands, published by the shell once per frame for the Pads node.
    ctx.provide(Arc::new(crate::player_bus::PlayerBus::new()));
    ctx.provide_named("cutoff", cutoff)
        .provide_named("sensitivity", sensitivity)
        .provide_named("nav_speed", nav_speed)
        .provide_named("master_volume", master_volume)
        .provide_named("show_cpu", show_cpu)
        .provide_named("accent", accent)
        .provide_named("background", background);
    ctx
}

#[cfg(test)]
mod installation_contract_tests {
    use super::*;
    use crate::app::{Input, SystemRole};
    use crate::display::FrameBuffer;
    struct OptionalApp;
    impl App for OptionalApp {
        fn tick(&mut self, _: &Input) {}
        fn draw(&mut self, _: &mut FrameBuffer) {}
        fn system_role(&self) -> Option<SystemRole> { Some(SystemRole::Mixer) }
    }
    #[test]
    fn missing_duplicate_and_renamed_apps_are_independent() {
        fn optional(_: &AppContext, _: &str) -> Box<dyn App> {
            Box::new(OptionalApp)
        }
        let mut ctx = AppContext::new();
        ctx.provide(Arc::new(AudioBus::new())).provide(Arc::new(ModBus::new()));
        let registry = Registry::with_factories(ctx, &[("mixer", optional)]);
        let m = |id: &str, name: &str| AppManifest { id: id.into(), name: name.into(), ..Default::default() };
        let manifests = vec![m("removed", "Unavailable"), m("mixer", "Renamed service"), m("mixer", "Duplicate")];
        let mut apps = registry.build(&manifests);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].0, "Renamed service");
        assert_eq!(apps[0].1.system_role(), Some(SystemRole::Mixer));
        apps[0].1.tick(&Input::default());
        assert!(registry.build(&[]).is_empty());
        assert!(registry.build(&manifests[..1]).is_empty());
    }
}

/// The manifest is the patching contract: each app's `mod_inputs` must
/// list exactly what the app registers on the ModBus when built, so its
/// inputs can be offered before it's ever opened. Run with
/// `PORTAMAX_WRITE_MANIFESTS=1` to rewrite the manifests from the code.
#[cfg(test)]
pub(crate) mod manifest_contract_tests {
    use super::*;
    use crate::audio_devices::AudioDeviceState;
    use crate::midi_map::MidiMap;
    use crate::mixer_bus::MixerBus;
    use crate::theme;
    use crate::util::AtomicF32;

    /// Manifests of apps shelved in `attic/apps` (off the device, their
    /// source still here because other code shares it): the note-bus
    /// contract tests keep using them as their plain test instruments.
    pub(crate) fn shelved_manifests(ids: &[&str]) -> Vec<crate::manifest::AppManifest> {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/attic/apps"));
        crate::manifest::discover(dir).into_iter().filter(|m| ids.contains(&m.id.as_str())).collect()
    }

    pub(crate) fn test_context(modbus: Arc<ModBus>) -> AppContext {
        standard_context(
            Arc::new(AtomicF32::new(1000.0)),
            Arc::new(AudioDeviceState::new("test".into())),
            Arc::new(AtomicF32::new(0.1)),
            Arc::new(AtomicF32::new(3.0)),
            modbus,
            Arc::new(AudioBus::new()),
            Arc::new(AtomicF32::new(1.0)),
            Arc::new(MixerBus::new()),
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
            Arc::new(MidiMap::new()),
            Arc::new(theme::ThemeColor::new(theme::ACCENT_DEFAULT_HUE, theme::ACCENT_DEFAULT_SAT, theme::ACCENT_DEFAULT_VAL)),
            Arc::new(theme::ThemeColor::new(theme::BG_DEFAULT_HUE, theme::BG_DEFAULT_SAT, theme::BG_DEFAULT_VAL)),
            Arc::new(NoteBus::new()),
        )
    }

    fn fresh_registry(modbus: Arc<ModBus>) -> Registry {
        Registry::new(test_context(modbus))
    }

    /// The manifest's own text with its `mod_inputs` replaced (every other
    /// field, comment and line kept as written).
    fn manifest_text(old: &str, inputs: &[String], outputs: &[String]) -> String {
        let mut s = String::new();
        let mut skipping = false;
        for line in old.lines() {
            let t = line.trim_start();
            if skipping {
                if t.starts_with(']') {
                    skipping = false;
                }
                continue;
            }
            if t.starts_with("# Modulation inputs this app registers") || t.starts_with("# Modulation outputs this app publishes") {
                continue;
            }
            if t.starts_with("mod_inputs") || t.starts_with("mod_outputs") {
                skipping = !t.contains(']');
                continue;
            }
            s.push_str(line);
            s.push('\n');
        }
        if !inputs.is_empty() {
            s.push_str("# Modulation inputs this app registers (checked by registry.rs's tests).\nmod_inputs = [\n");
            for n in inputs {
                s.push_str(&format!("    {n:?},\n"));
            }
            s.push_str("]\n");
        }
        if !outputs.is_empty() {
            s.push_str("# Modulation outputs this app publishes (checked by registry.rs's tests).\nmod_outputs = [\n");
            for n in outputs {
                s.push_str(&format!("    {n:?},\n"));
            }
            s.push_str("]\n");
        }
        s
    }

    /// The three kinds of cable a patch draws are real: notes route, audio
    /// chains, a mod output becomes a CV Tools lane, and unplugging undoes each.
    #[test]
    fn a_patch_wires_real_apps_together_and_unwires_them() {
        use crate::patch::{Link, Patch};
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let w = crate::rig::Wiring { notes: ctx.get::<NoteBus>(), audio: ctx.get::<AudioBus>(), mixer: ctx.get::<MixerBus>(), modbus: Arc::clone(&modbus) };
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let roles = crate::rig::Roles::new(manifests.clone());
        let mut p = Patch::new("t");
        for a in ["Marbles", "Plaits", "Clouds", "CV Tools"] { p.add(a); }

        p.link(Link::Notes { from: "Marbles".into(), to: "Plaits".into() }, &mut apps, &roles, &w).expect("notes");
        let slot = w.notes.instrument_index("Plaits").unwrap();
        assert!(w.notes.sources().iter().any(|(n, _, r)| n.starts_with("Marbles") && r.load(std::sync::atomic::Ordering::Relaxed) == slot), "Marbles plays Plaits");

        p.link(Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 }, &mut apps, &roles, &w).expect("audio");

        p.link(Link::Mod { source: "Marbles: X1".into(), target: "Plaits: Harmonics".into(), depth: 0.5, lane: 0, invert: false }, &mut apps, &roles, &w).expect("mod");
        let cv = apps.iter().position(|(n, _)| n == "CV Tools").unwrap();
        let target = modbus.index_of("Plaits: Harmonics").unwrap();
        let (_, spec) = apps[cv].1.cv_lane_for(target).expect("a CV lane now feeds the dial");
        assert_eq!(spec.from, modbus.source_index("Marbles: X1"));
        assert_eq!(modbus.targets_of_source(modbus.source_index("Marbles: X1").unwrap()), vec!["Plaits: Harmonics".to_string()], "Marbles' own screen says what it moves");

        // A link to something that cannot take it says so and records nothing.
        let before = p.links.len();
        assert!(p.link(Link::Audio { from: "Plaits".into(), to: "Marbles".into(), port: 0, out: 0 }, &mut apps, &roles, &w).is_err());
        assert_eq!(p.links.len(), before);

        // Unplugging lets go of each.
        for i in (0..p.links.len()).rev() { p.unlink(i, &mut apps, &w); }
        assert!(apps[cv].1.cv_lane_for(target).is_none(), "the lane is freed");
        assert!(modbus.targets_of_source(modbus.source_index("Marbles: X1").unwrap()).is_empty());
        assert!(w.notes.sources().iter().filter(|(n, _, _)| n.starts_with("Marbles")).all(|(_, _, r)| r.load(std::sync::atomic::Ordering::Relaxed) != slot), "Marbles no longer plays Plaits");
    }

    /// Sound reaches the Mixer by default (every channel starts open); sending an app's audio to
    /// the Mixer or cutting it is remembered by the patch, an effect insert takes the source out of
    /// the Mixer, and taking the insert away (or the app off the map) hands it back.
    #[test]
    fn audio_goes_to_the_mixer_by_default_a_cut_is_remembered_and_an_effect_is_an_insert() {
        use crate::patch::{Link, Patch};
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| ["plaits", "clouds", "adsr", "pads"].contains(&m.id.as_str())).collect();
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let w = crate::rig::Wiring { notes: ctx.get::<NoteBus>(), audio: ctx.get::<AudioBus>(), mixer: ctx.get::<MixerBus>(), modbus: Arc::clone(&modbus) };
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let roles = crate::rig::Roles::new(manifests.clone());
        let fader = |n: &str| crate::rig::mixer_index(&w.mixer, n).and_then(|i| w.mixer.level(i)).unwrap_or_else(|| panic!("{n} has a Mixer channel")).get();
        let mut p = Patch::new("t");
        p.add_at("Plaits", 0.0, 0.0);
        p.add_at("Clouds", 300.0, 0.0);
        for (_, a) in apps.iter_mut() { a.on_enter(); a.on_exit(); }
        assert_eq!(fader("Plaits"), 1.0, "a new instrument is heard through the Mixer with nothing cabled");
        let dry = || crate::rig::source_gate(&w.audio, "Plaits").unwrap().dry();
        p.set_in_mixer("Plaits", false, &mut apps, &w);
        assert_eq!((fader("Plaits"), dry()), (1.0, 0.0), "a cut closes the dry send and leaves the fader");
        assert_eq!(p.mixer_cut, vec!["Plaits".to_string()]);
        // The cut is saved with the patch and applied again when it is opened.
        let json = serde_json::to_string(&p).unwrap();
        let mut q: Patch = serde_json::from_str(&json).unwrap();
        crate::rig::source_gate(&w.audio, "Plaits").unwrap().set_dry(1.0);
        assert!(q.apply(&mut apps, &roles, &w).is_empty());
        assert_eq!(dry(), 0.0, "opening the patch re-cuts it");
        // An old patch file (no field) still loads.
        let old: Patch = serde_json::from_str(r#"{"name":"old","boxes":[],"links":[]}"#).unwrap();
        assert!(old.mixer_cut.is_empty());
        q.set_in_mixer("Plaits", true, &mut apps, &w);
        assert_eq!((fader("Plaits"), dry()), (1.0, 1.0));
        assert!(q.mixer_cut.is_empty());
        // An effect is an insert: the source leaves the Mixer; unplugging gives it back.
        q.link(Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 }, &mut apps, &roles, &w).expect("audio into Clouds");
        assert_eq!(fader("Plaits"), 1.0, "an insert does not touch the fader");
        assert_eq!(crate::rig::source_gate(&w.audio, "Plaits").unwrap().dry(), 0.0, "it closes the dry send: the source leaves the Mixer");
        q.unlink(0, &mut apps, &w);
        assert_eq!(fader("Plaits"), 1.0, "unplugging hands it back");
    }

    /// Two sources on one dial are summed by the real CV Tools lanes, each with its own
    /// depth and direction; unplugging one leaves the other.
    #[test]
    fn two_sources_on_one_dial_are_summed_and_each_can_be_taken_away() {
        use crate::patch::{Link, Patch};
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| ["marbles", "plaits", "cv_tools"].contains(&m.id.as_str())).collect();
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let w = crate::rig::Wiring { notes: ctx.get::<NoteBus>(), audio: ctx.get::<AudioBus>(), mixer: ctx.get::<MixerBus>(), modbus: Arc::clone(&modbus) };
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let roles = crate::rig::Roles::new(manifests.clone());
        let mut p = Patch::new("t");
        for a in ["Marbles", "Plaits", "CV Tools"] { p.add(a); }
        let dial = "Plaits: Harmonics";
        let mk = |s: &str, depth: f32| Link::Mod { source: s.into(), target: dial.into(), depth, lane: 0, invert: false };
        p.link(mk("Marbles: X1", 1.0), &mut apps, &roles, &w).expect("first source");
        p.link(mk("Marbles: Y", 0.5), &mut apps, &roles, &w).expect("a second source on the same dial");
        assert!(p.link(mk("Marbles: Y", 0.5), &mut apps, &roles, &w).is_err(), "the same cable twice is refused");
        assert_eq!(p.mods_into(dial), vec![0, 1]);
        assert_eq!(modbus.sources_of_target(modbus.index_of(dial).unwrap()).len(), 2, "both are bound, for the sources' own screens");
        let cv = apps.iter().position(|(n, _)| n == "CV Tools").unwrap();
        apps[cv].1.on_enter();
        let mut cp = apps[cv].1.audio_processor().unwrap();
        let (x1, y) = (modbus.source_index("Marbles: X1").unwrap(), modbus.source_index("Marbles: Y").unwrap());
        let t = modbus.index_of(dial).unwrap();
        let settle = |cp: &mut Box<dyn crate::audio::AudioProcessor>| { let mut out = [0.0f32; 1024]; for _ in 0..200 { modbus.set_source(x1, 0.4); modbus.set_source(y, 0.2); cp.process(&mut out, 2, 48_000.0); } modbus.peek(t).unwrap() };
        let both = settle(&mut cp);
        assert!((both - 0.5).abs() < 0.03, "0.4 * 1.0 + 0.2 * 0.5 = 0.5, got {both}");
        p.set_mod(1, 0.5, true, &mut apps, &w).expect("flip the second source");
        let flipped = settle(&mut cp);
        assert!((flipped - 0.3).abs() < 0.03, "inverted, the second subtracts: 0.4 - 0.1, got {flipped}");
        p.unlink(1, &mut apps, &w);
        let alone = settle(&mut cp);
        assert!((alone - 0.4).abs() < 0.03, "taking the second away leaves the first, got {alone}");
        assert_eq!(modbus.sources_of_target(t), vec!["Marbles: X1".to_string()]);
    }

    /// The jacks are really wired: a Stages ADSR patched to a voice's Level shapes its
    /// amplitude through the Patch map's own CV lane, and a CV on V/Oct moves its pitch.
    #[test]
    fn an_envelope_patched_to_level_shapes_a_voice_and_cv_on_voct_moves_its_pitch() {
        use crate::patch::{Link, Patch};
        use crate::app::Input;
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| ["plaits", "stages", "cv_tools"].contains(&m.id.as_str())).collect();
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let w = crate::rig::Wiring { notes: ctx.get::<NoteBus>(), audio: ctx.get::<AudioBus>(), mixer: ctx.get::<MixerBus>(), modbus: Arc::clone(&modbus) };
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let roles = crate::rig::Roles::new(manifests.clone());
        let at = |apps: &Vec<(String, Box<dyn crate::app::App>)>, n: &str| apps.iter().position(|(name, _)| name == n).unwrap();
        let (plaits, stages, cv) = (at(&apps, "Plaits"), at(&apps, "Stages"), at(&apps, "CV Tools"));
        let mut p = Patch::new("t");
        for a in ["Stages", "Plaits", "CV Tools"] { p.add(a); }
        // The ADSR cable, made the way the map makes it (jack depth is full).
        let depth = crate::patch_map::default_depth("Plaits: Level");
        p.link(Link::Mod { source: "Stages: Value".into(), target: "Plaits: Level".into(), depth, lane: 0, invert: false }, &mut apps, &roles, &w).expect("an envelope can patch to Level");
        let mut procs: Vec<_> = [plaits, stages, cv].iter().map(|i| { apps[*i].1.on_enter(); apps[*i].1.audio_processor().unwrap() }).collect();
        let (mut vp, mut sp, mut cp) = (procs.remove(0), procs.remove(0), procs.remove(0));
        // The cable above already started Stages (a stopped source is started by `Patch::link`).
        if apps[stages].1.running() == Some(false) {
            apps[stages].1.toggle_running();
        }
        let pad = |on: bool| Input { grid: std::array::from_fn(|i| on && i == 12), ..Default::default() };
        // Blocks of 512 frames: returns (rms of the voice, the ADSR's value) per block.
        let mut run = |apps: &mut Vec<(String, Box<dyn crate::app::App>)>, gate: bool, blocks: usize| -> Vec<(f32, f32)> {
            let mut out = Vec::new();
            for _ in 0..blocks {
                apps[plaits].1.tick(&pad(true)); // the voice's key is held throughout
                apps[stages].1.tick(&pad(gate));
                let mut buf = vec![0.0f32; 512];
                sp.process(&mut buf, 1, 48_000.0);
                cp.process(&mut buf, 1, 48_000.0);
                buf.fill(0.0);
                vp.process(&mut buf, 1, 48_000.0);
                let rms = (buf.iter().map(|v| v * v).sum::<f32>() / buf.len() as f32).sqrt();
                out.push((rms, modbus.peek_source(modbus.source_index("Stages: Value").unwrap())));
            }
            out
        };
        // Gate low: the ADSR sits at zero, so the patched Level closes the voice.
        let closed = run(&mut apps, false, 40);
        let closed_rms = closed.iter().skip(10).map(|b| b.0).fold(0.0f32, f32::max);
        // Gate high: the envelope attacks and sustains; the voice opens with it.
        let open = run(&mut apps, true, 400);
        let peak_env = open.iter().map(|b| b.1).fold(0.0f32, f32::max);
        let open_rms = open.iter().map(|b| b.0).fold(0.0f32, f32::max);
        assert!(peak_env > 0.9, "the ADSR attacks ({peak_env})");
        assert!(open_rms > 0.02, "the voice sounds once the envelope opens it ({open_rms})");
        assert!(closed_rms < open_rms * 0.05, "with the envelope at zero the voice is shut: {closed_rms} vs {open_rms}");
        // The release closes it again.
        let released = run(&mut apps, false, 400);
        let tail = released.last().unwrap().0;
        assert!(tail < open_rms * 0.1, "released envelope shuts the voice: {tail} vs {open_rms}");
        // Unplug the cable: Level goes back to full, whatever the envelope does.
        for i in (0..p.links.len()).rev() { p.unlink(i, &mut apps, &w); }
        std::thread::sleep(std::time::Duration::from_millis(1100)); // the jack notices nothing is writing it
        let free = run(&mut apps, false, 40);
        assert!(free.iter().skip(20).map(|b| b.0).fold(0.0f32, f32::max) > open_rms * 0.5, "unpatched Level is full");

        // CV -> V/Oct: 0.2 on the bus is one volt, one octave up.
        let cvw = |v: f32| modbus.get(modbus.index_of("Plaits: V/Oct").unwrap()).unwrap().set(v);
        let mut pitch = |apps: &mut Vec<(String, Box<dyn crate::app::App>)>, v: f32| -> f32 {
            let mut all = Vec::new();
            for b in 0..60 {
                cvw(v);
                apps[plaits].1.tick(&pad(true));
                let mut buf = vec![0.0f32; 512];
                vp.process(&mut buf, 1, 48_000.0);
                if b >= 20 { all.extend(buf); }
            }
            // Fundamental by autocorrelation: the shortest lag that is nearly as strong as the best.
            let n = 8192.min(all.len() - 2048);
            let r: Vec<f32> = (0..1500).map(|lag| (0..n).map(|i| all[i] * all[i + lag]).sum::<f32>()).collect();
            let best = r.iter().skip(40).cloned().fold(f32::MIN, f32::max);
            let lag = (40..1500).find(|&l| r[l] > 0.9 * best && r[l] >= r[l - 1] && r[l] >= r[l + 1]).unwrap();
            48_000.0 / lag as f32
        };
        let base = pitch(&mut apps, 0.0);
        let up = pitch(&mut apps, 0.2);
        let ratio = up / base;
        assert!((ratio - 2.0).abs() < 0.12, "+1 V is an octave: {base} Hz -> {up} Hz (x{ratio})");
    }

    /// The Pads node is a real source: its Notes cable follows the screen until it is rewired
    /// (then it pins the pads to that instrument; cut, to nothing), and its gate, V/Oct and
    /// envelope cables really play a voice through the patch map's own CV lanes.
    #[test]
    fn pads_through_an_adsr_play_a_voice_and_its_notes_cable_pins_cuts_and_follows() {
        use crate::patch::{Link, Patch};
        use crate::controller::performance::Target;
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| ["plaits", "pads", "adsr", "cv_tools"].contains(&m.id.as_str())).collect();
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let player = ctx.get::<crate::player_bus::PlayerBus>();
        let w = crate::rig::Wiring { notes: ctx.get::<NoteBus>(), audio: ctx.get::<AudioBus>(), mixer: ctx.get::<MixerBus>(), modbus: Arc::clone(&modbus) };
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let roles = crate::rig::Roles::new(manifests.clone());
        let at = |apps: &Vec<(String, Box<dyn crate::app::App>)>, n: &str| apps.iter().position(|(name, _)| name == n).unwrap();
        let (plaits, pads, adsr, cv) = (at(&apps, "Plaits"), at(&apps, "Pads"), at(&apps, "ADSR"), at(&apps, "CV Tools"));
        let mut p = Patch::new("t");
        for a in ["Pads", "ADSR", "Plaits", "CV Tools"] { p.add(a); }

        // Out of the box the pads follow the screen: no pin, no cut.
        assert_eq!(crate::apps::pads::cable_target(&w.notes, &apps), None);
        // Cabled to Plaits they are pinned to it (the app the instrument belongs to).
        p.link(Link::Notes { from: "Pads".into(), to: "Plaits".into() }, &mut apps, &roles, &w).expect("pads can play an instrument");
        assert_eq!(crate::apps::pads::cable_target(&w.notes, &apps), Some(Target::Instrument(plaits)));
        // Cut (the cable removed), they play nothing.
        p.unlink(0, &mut apps, &w);
        assert_eq!(crate::apps::pads::cable_target(&w.notes, &apps), Some(Target::Off));

        // Gate -> Plaits Trig, Gate -> ADSR Gate, Envelope -> Plaits Level, V/Oct -> Plaits V/Oct.
        let cable = |p: &mut Patch, apps: &mut Vec<(String, Box<dyn crate::app::App>)>, s: &str, t: &str| {
            let depth = crate::patch_map::default_depth(t);
            p.link(Link::Mod { source: s.into(), target: t.into(), depth, lane: 0, invert: false }, apps, &roles, &w).unwrap_or_else(|e| panic!("{s} -> {t}: {e}"));
        };
        cable(&mut p, &mut apps, "Pads: Gate", "Plaits: Trig");
        cable(&mut p, &mut apps, "Pads: Gate", "ADSR: Gate");
        cable(&mut p, &mut apps, "ADSR: Envelope", "Plaits: Level");
        cable(&mut p, &mut apps, "Pads: V/Oct", "Plaits: V/Oct");
        let mut procs: Vec<_> = [pads, adsr, cv, plaits].iter().map(|i| { apps[*i].1.on_enter(); apps[*i].1.audio_processor().unwrap() }).collect();
        let key = |note: Option<usize>| { let mut i = crate::app::Input::default(); if let Some(n) = note { i.midi_keys.0[n] = 100; } player.publish(&i); };
        let mut run = |note: Option<usize>, blocks: usize| -> Vec<(f32, f32, Vec<f32>)> {
            let mut out = Vec::new();
            for _ in 0..blocks {
                key(note);
                let mut voice = vec![0.0f32; 512];
                for (n, pr) in procs.iter_mut().enumerate() {
                    let mut buf = vec![0.0f32; 512];
                    pr.process(&mut buf, 1, 48_000.0);
                    if n == 3 { voice = buf; }
                }
                let rms = (voice.iter().map(|v| v * v).sum::<f32>() / voice.len() as f32).sqrt();
                out.push((rms, modbus.peek_source(modbus.source_index("ADSR: Envelope").unwrap()), voice));
            }
            out
        };
        // No key: the envelope is shut and so is the voice, whatever Plaits would play.
        let idle = run(None, 40);
        let idle_rms = idle.iter().skip(10).map(|b| b.0).fold(0.0f32, f32::max);
        // A key: the gate opens the ADSR, which opens Level; the voice sounds.
        let held = run(Some(60), 300);
        let env_peak = held.iter().map(|b| b.1).fold(0.0f32, f32::max);
        let rms_peak = held.iter().map(|b| b.0).fold(0.0f32, f32::max);
        assert!(env_peak > 0.6, "the ADSR follows the pads' gate ({env_peak})");
        assert!(rms_peak > 0.02, "and the voice sounds ({rms_peak})");
        assert!(idle_rms < rms_peak * 0.05, "with no key the voice is shut: {idle_rms} vs {rms_peak}");
        // Let go: the release closes it.
        let released = run(None, 400);
        assert!(released.last().unwrap().0 < rms_peak * 0.1, "released: {}", released.last().unwrap().0);
        // Pitch: middle C then the C above is an octave (V/Oct 0.0 then 0.2).
        let pitch = |blocks: Vec<(f32, f32, Vec<f32>)>| -> f32 {
            let all: Vec<f32> = blocks.iter().skip(20).flat_map(|b| b.2.iter().copied()).collect();
            let n = 8192.min(all.len() - 2048);
            let r: Vec<f32> = (0..1500).map(|lag| (0..n).map(|i| all[i] * all[i + lag]).sum::<f32>()).collect();
            let best = r.iter().skip(40).cloned().fold(f32::MIN, f32::max);
            let lag = (40..1500).find(|&l| r[l] > 0.9 * best && r[l] >= r[l - 1] && r[l] >= r[l + 1]).unwrap();
            48_000.0 / lag as f32
        };
        let _ = run(None, 200);
        let low = pitch(run(Some(60), 60));
        let _ = run(None, 200);
        let high = pitch(run(Some(72), 60));
        assert!((high / low - 2.0).abs() < 0.12, "Pads V/Oct moves Plaits an octave: {low} Hz -> {high} Hz");
    }

    #[test]
    fn every_manifest_declares_exactly_the_inputs_its_app_registers() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let write = std::env::var_os("PORTAMAX_WRITE_MANIFESTS").is_some();
        let mut wrong = Vec::new();
        for m in crate::manifest::discover(dir) {
            let modbus = Arc::new(ModBus::new());
            let registry = fresh_registry(Arc::clone(&modbus));
            let Some(make) = registry.constructor(&m) else { continue };
            let _app = make();
            let registered = modbus.names();
            let published = modbus.source_names();
            if registered != m.mod_inputs || published != m.mod_outputs {
                if write {
                    let path = if dir.join(&m.id).is_dir() { dir.join(&m.id).join("manifest.toml") } else { dir.join(format!("{}.toml", m.id)) };
                    let old = std::fs::read_to_string(&path).unwrap_or_default();
                    std::fs::write(path, manifest_text(&old, &registered, &published)).unwrap();
                }
                wrong.push(format!("{}: manifest {:?}/{:?} vs code {:?}/{:?}", m.id, m.mod_inputs, m.mod_outputs, registered, published));
            }
        }
        assert!(write || wrong.is_empty(), "manifests out of date: run tools/sync_manifests.sh (it rewrites mod_inputs from the code) and commit:\n{}", wrong.join("\n"));
    }

    /// The drop-in promise, checked for the whole `apps/` folder: every
    /// manifest has code behind it, ids and names are unique (the buses key
    /// on names, so two apps sharing one would share a slot), everything a
    /// manifest offers other apps is really declared, and every app can be
    /// entered, ticked, drawn and run without panicking or emitting NaN.
    /// The control contract, held against every installed app with real
    /// input: the hint line is one line and does not repeat the F bar, the app
    /// draws something, and it answers the D-pad. Hard failures stop the suite;
    /// the rest are printed so they can be worked down.
    #[test]
    fn every_installed_app_keeps_the_control_contract() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let ctx = test_context(Arc::new(ModBus::new()));
        let registry = Registry::new(ctx);
        // The O&C apps hold a process-wide firmware slot while they exist, which
        // their own tests need, so they are dropped before the long loop.
        let mut apps: Vec<_> = manifests.iter().zip(registry.build(&manifests)).filter(|(m, _)| !m.id.starts_with("oc")).collect();
        let mut hard = Vec::new();
        let mut soft = Vec::new();
        let mut fb = crate::display::FrameBuffer::new();
        for (_, (name, app)) in apps.iter_mut() {
            app.on_enter();
            for _ in 0..5 { app.tick(&crate::app::Input::default()); }
            app.draw(&mut fb);
            let first = fb.panel_buffer().to_vec();
            if !app.wants_fullscreen() {
                if first.iter().all(|p| *p == first[0]) { hard.push(format!("{name}: draws a blank screen")); }
                for p in crate::contract::hint_problems(&app.hint()) { soft.push(format!("{name}: {p}")); }
                // The D-pad must do something visible within a few presses.
                let mut moved = false;
                for press in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                    for _ in 0..3 {
                        let input = crate::app::Input { navigation_steps: press.1, nav_x: press.0, knob2: press.0, ..Default::default() };
                        app.tick(&input);
                        app.draw(&mut fb);
                        if fb.panel_buffer() != &first[..] { moved = true; }
                    }
                }
                if !moved { soft.push(format!("{name}: the D-pad changes nothing on screen")); }
            }
            app.on_exit();
        }
        if !soft.is_empty() { eprintln!("CONTROL CONTRACT, to fix ({}):\n  {}", soft.len(), soft.join("\n  ")); }
        assert!(hard.is_empty(), "apps that fail the control contract: {hard:?}");
        let bad_hints: Vec<_> = soft.iter().filter(|s| s.contains("no hint line") || s.contains("repeats F") || s.contains("does not have")).collect();
        assert!(bad_hints.is_empty(), "hints that break the contract: {bad_hints:#?}");
    }

    #[test]
    fn every_installed_app_is_wired_up_and_runs() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        assert!(!manifests.is_empty());
        let ctx = test_context(Arc::new(ModBus::new()));
        let notes = ctx.get::<NoteBus>();
        let registry = Registry::new(ctx);

        let missing: Vec<_> = manifests.iter().filter(|m| !registry.implements(m)).map(|m| format!("{} (module {:?})", m.id, m.module())).collect();
        assert!(missing.is_empty(), "manifests with no `pub fn create` in src/apps: {missing:?}");
        let mut seen = HashSet::new();
        for m in &manifests {
            assert!(seen.insert(("id", m.id.clone())), "duplicate app id {}", m.id);
            assert!(seen.insert(("name", m.name.clone())), "duplicate app name {:?} (the buses key on names)", m.name);
            assert!(!m.category.is_empty() && !m.description.is_empty(), "{}: the launcher needs a category and a description", m.id);
        }

        let mut apps = registry.build(&manifests);
        assert_eq!(apps.len(), manifests.len(), "every manifest becomes an app");
        // Ports are read from manifests, so a manifest that says it takes audio must be right.
        for (m, (_, app)) in manifests.iter().zip(apps.iter_mut()) {
            // The O&C apps claim a process-wide firmware slot while entered (their own tests need it), and none takes audio.
            if !m.id.starts_with("oc") {
                app.on_enter();
                app.on_exit();
            }
            let takes = app.set_audio_input(0, None);
            assert_eq!(takes, m.audio_in, "{}: manifest audio_in = {} but the app answers {}", m.id, m.audio_in, takes);
        }
        let instruments = notes.instruments();
        let sources = notes.sources();
        for m in &manifests {
            if m.notes_in {
                assert!(instruments.iter().any(|(_, n, owner)| n == &m.name && owner == &m.id), "{}: notes_in but not an instrument on the note bus", m.id);
            }
            for out in &m.note_outputs {
                assert!(sources.iter().any(|(n, owner, _)| n == out && owner == &m.id), "{}: note output {out:?} is not declared", m.id);
            }
        }

        let engine = crate::audio::new_engine(Arc::new(AtomicF32::new(1.0)));
        // The O&C apps each claim a process-wide firmware slot while they are
        // running, which their own tests (running in parallel) also need, so
        // they are only checked as far as building and declaring above.
        let exclusive = |i: usize| manifests[i].module() == "oc";
        for (i, (_, app)) in apps.iter_mut().enumerate() {
            if exclusive(i) {
                continue;
            }
            if let Some(p) = app.audio_processor() {
                engine.add(p);
            }
        }
        let mut fb = crate::display::FrameBuffer::new();
        for (i, (name, app)) in apps.iter_mut().enumerate() {
            if exclusive(i) {
                continue;
            }
            app.on_enter();
            app.tick(&crate::app::Input::default());
            app.background_tick();
            app.draw(&mut fb);
            let _ = app.slint_rows();
            let _ = name;
        }
        let mut out = [0.0f32; 1024];
        for _ in 0..4 {
            engine.process(&mut out, 2, 48_000.0);
            assert!(out.iter().all(|x| x.is_finite()), "an app produced NaN or infinity");
        }
    }

    /// The whole point: an app nobody has opened still shows its inputs,
    /// a source can write into them, and that write wakes the app, which
    /// picks up the very handle the source was writing.
    #[test]
    fn an_unopened_apps_inputs_are_patchable_and_wake_it() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| m.id == "plaits" || m.id == "turing_machine").collect();
        let modbus = Arc::new(ModBus::new());
        let registry = fresh_registry(Arc::clone(&modbus));
        let mut apps = registry.build(&manifests);
        let idx = modbus.index_of("Plaits: Harmonics").expect("declared before Plaits exists");
        let groups = modbus.apps();
        assert!(groups.iter().any(|(a, v)| a == "Plaits" && v.contains(&idx)), "{groups:?}");
        assert!(!modbus.is_claimed(idx), "Plaits isn't built yet");
        // a source writes into it...
        modbus.get(idx).unwrap().set(0.25);
        // ...and the next background tick builds Plaits, which registers
        // its Harmonics input and gets the patched handle back.
        let before = modbus.len();
        for (_, app) in apps.iter_mut() {
            app.background_tick();
        }
        assert!(modbus.is_claimed(idx), "the write woke Plaits");
        assert_eq!(modbus.len(), before, "registering reused the declared inputs");
        assert_eq!(modbus.get(idx).unwrap().get(), 0.25);
    }

    /// The note bus end to end: Anemone, routed to Voltage, plays Voltage
    /// -- which is never opened -- and Anemone's own voices stay silent.
    #[test]
    fn bloom_plays_an_unopened_instrument_through_the_note_bus() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| m.id == "bloom").chain(shelved_manifests(&["voltage"])).collect();
        let ctx = test_context(Arc::new(ModBus::new()));
        let notes = ctx.get::<NoteBus>();
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let engine = crate::audio::new_engine(Arc::new(AtomicF32::new(1.0)));
        for (_, app) in apps.iter_mut() {
            engine.add(app.audio_processor().unwrap());
        }
        let voltage = notes.instrument_index("Voltage").expect("Voltage is declared as an instrument");
        let bloom_routes: Vec<_> = notes.sources().into_iter().filter(|(n, _, _)| n.starts_with("Anemone Shape ")).map(|(_, _, r)| r).collect();
        assert_eq!(bloom_routes.len(), 8, "each of Anemone's eight shapes has its own output");
        let bloom = apps.iter().position(|(n, _)| n == "Anemone").unwrap();
        apps[bloom].1.on_enter();
        for r in &bloom_routes {
            r.store(voltage, std::sync::atomic::Ordering::Relaxed);
        }
        apps[bloom].1.toggle_running();
        let mut heard = 0.0f32;
        let mut voltage_woke = false;
        for _ in 0..600 {
            apps[bloom].1.tick(&crate::app::Input::default());
            for (_, app) in apps.iter_mut() {
                app.background_tick();
            }
            voltage_woke |= notes.requested("voltage");
            let mut out = [0.0f32; 1024];
            engine.process(&mut out, 2, 48_000.0);
            heard = heard.max(out.iter().fold(0.0, |m, x| m.max(x.abs())));
        }
        assert!(voltage_woke, "Anemone's notes reached Voltage");
        assert!(heard > 0.01, "and Voltage sounded them ({heard})");
    }

    /// A source lists and edits the settings of the instrument it plays
    /// without touching the other app: asking builds and wakes the
    /// instrument, which publishes its settings; an edit queued on the bus is
    /// applied by the instrument's own wrapper on its next tick.
    #[test]
    fn a_source_lists_and_edits_the_settings_of_the_instrument_it_plays() {
        let manifests: Vec<_> = shelved_manifests(&["synth"]);
        let ctx = test_context(Arc::new(ModBus::new()));
        let notes = ctx.get::<NoteBus>();
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let slot = notes.instrument_index("Synth").expect("Synth is an instrument");
        assert!(notes.instrument_settings(slot).is_empty(), "nothing is published before the first ask");
        for (_, app) in apps.iter_mut() {
            app.background_tick();
        }
        let rows = notes.instrument_settings(slot);
        assert!(rows.len() >= 2, "the instrument woke and published its settings: {rows:?}");
        let (i, before) = rows.iter().enumerate().find(|(_, r)| r.label.to_lowercase().contains("cutoff")).map(|(i, r)| (i, r.value.clone())).expect("a cutoff setting");
        notes.adjust_instrument_setting(slot, i, -5);
        for (_, app) in apps.iter_mut() {
            app.background_tick();
        }
        let after = notes.instrument_settings(slot)[i].value.clone();
        assert_ne!(before, after, "the queued edit reached the instrument");
    }

    /// The user-facing result: a source's own menu shows the settings of the
    /// instrument it plays right under its Plays row, and editing one of
    /// those rows changes the instrument.
    #[test]
    fn a_sources_menu_lists_the_instruments_settings_under_plays() {
        let manifests: Vec<_> = shelved_manifests(&["hum", "synth"]);
        let ctx = test_context(Arc::new(ModBus::new()));
        let notes = ctx.get::<NoteBus>();
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let synth = notes.instrument_index("Synth").expect("Synth is an instrument");
        let route = notes.sources().into_iter().find(|(n, _, _)| n == "Hum").expect("Hum's output is declared").2;
        route.store(synth, std::sync::atomic::Ordering::Relaxed);
        let hum = apps.iter().position(|(n, _)| n == "Hum").unwrap();
        apps[hum].1.on_enter();
        let rows_of = |apps: &mut Vec<(String, Box<dyn App>)>| {
            // The menu asking (every frame it is drawn) is what starts the
            // instrument publishing, so ask first, then let the frames run.
            let _ = apps[hum].1.slint_rows();
            for _ in 0..3 {
                for (_, app) in apps.iter_mut() {
                    app.background_tick();
                }
            }
            apps[hum].1.slint_rows()
        };
        let rows = rows_of(&mut apps);
        let plays = rows.iter().position(|r| r.0 == "Plays").expect("a Plays row");
        assert_eq!(plays, 0, "Plays leads the menu");
        assert!(rows[plays + 1].0.starts_with("  "), "the instrument's settings come right under it: {rows:?}");
        let cutoff = rows.iter().position(|r| r.0.trim().to_lowercase().contains("cutoff")).expect("Synth's cutoff is listed");
        let before = rows[cutoff].1.clone();
        // Select that row and turn knob 2 down.
        for _ in 0..cutoff {
            apps[hum].1.tick(&crate::app::Input { navigation_steps: 1, ..Default::default() });
        }
        for _ in 0..4 {
            apps[hum].1.tick(&crate::app::Input { knob2: -1, ..Default::default() });
            for (_, app) in apps.iter_mut() {
                app.background_tick();
            }
        }
        let after = rows_of(&mut apps)[cutoff].1.clone();
        assert_ne!(before, after, "editing the listed row changed the instrument");
    }

    /// Audit: every instrument publishes settings through the note bus and
    /// they edit; every note source leads with Plays and lists them under it.
    /// Prints a table (--nocapture); the gaps fail the test.
    #[test]
    fn audit_every_source_and_instrument() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let ctx = test_context(Arc::new(ModBus::new()));
        let notes = ctx.get::<NoteBus>();
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let mut gaps: Vec<String> = Vec::new();
        let frames = |apps: &mut Vec<(String, Box<dyn App>)>| {
            for _ in 0..4 {
                for (_, app) in apps.iter_mut() {
                    app.background_tick();
                }
            }
        };
        let instruments = notes.instruments();
        for (slot, iname, _) in &instruments {
            let _ = notes.instrument_settings(*slot);
            frames(&mut apps);
            let rows = notes.instrument_settings(*slot);
            let mut changed = false;
            for i in 0..rows.len().min(60) {
                let before: Vec<String> = rows.iter().map(|r| r.value.clone()).collect();
                notes.adjust_instrument_setting(*slot, i, 3);
                frames(&mut apps);
                let _ = notes.instrument_settings(*slot);
                frames(&mut apps);
                let after: Vec<String> = notes.instrument_settings(*slot).iter().map(|r| r.value.clone()).collect();
                if after != before {
                    changed = true;
                    break;
                }
            }
            println!("AUDIT instrument {iname:<14} settings={:<3} editable={changed}", rows.len());
            if rows.is_empty() {
                gaps.push(format!("instrument {iname}: lists no settings"));
            } else if !changed {
                gaps.push(format!("instrument {iname}: settings read-only ({} rows)", rows.len()));
            }
        }
        let want = ["Synth", "Plaits"];
        // These keep Plays inside a group or a view of their own (a track, a
        // shape, the SETUP page, the PARAMS list) rather than at the top of a
        // flat menu, and Ledger's menu is the kit's control list, which has
        // nowhere to insert rows. The Studio picks each track's instrument on its MIXER view (PLAYS INTO), a full-screen panel with no parameter list. Trellis lists its sound and playing controls first (the route rows are the last three); Chordsmith opens on its Chord, Type and Slot rows
        // so a chord is one D-pad press away; Plays follows them. Their own tests cover them. Orrery has six rings; the NOTE OUT row for the focused ring is on its OUT page, not at the top of a flat menu. Constellation has 12 rows at most and no room for a Plays row: where its notes go is set on the patch map's Notes cable (its own tests cover that).
        // Super Synth exposes each part's destination and real controls on its LAYERS and TONE canvas panels; its routing tests cover those independent sources.
        let nested = |n: &str| ["Anemone Shape", "Madness", "Norns", "Sequencer T", "Session ", "Ledger T", "Chordsmith", "Studio T", "Studio Live", "Loom T", "Trellis", "Acid Lab", "Constellation", "Orrery Ring", "Super Synth "].iter().any(|p| n.starts_with(p));
        for (src, owner, route) in notes.sources() {
            if nested(&src) {
                continue;
            }
            let Some(ai) = manifests.iter().find(|m| m.id == owner).and_then(|m| apps.iter().position(|(n, _)| *n == m.name)) else {
                gaps.push(format!("source {src}: owner {owner} not built"));
                continue;
            };
            for iname in want {
                let Some(slot) = notes.instrument_index(iname) else { continue };
                apps[ai].1.on_enter();
                route.store(slot, std::sync::atomic::Ordering::Relaxed);
                for _ in 0..6 {
                    let _ = apps[ai].1.slint_rows();
                    frames(&mut apps);
                }
                let rows = apps[ai].1.slint_rows();
                let plays = rows.iter().position(|r| r.0.contains("Plays") || r.0 == "Engine");
                let under = plays.map(|p| rows.iter().skip(p + 1).take_while(|r| r.0.starts_with("  ")).count()).unwrap_or(0);
                let first = rows.iter().position(|r| !r.2).unwrap_or(0);
                println!("AUDIT source {src:<16} {iname:<12} plays={plays:?} first={first} under={under}  [{}]", rows.iter().take(3).map(|r| r.0.as_str()).collect::<Vec<_>>().join(" | "));
                match plays {
                    None => gaps.push(format!("source {src}: no Plays row")),
                    Some(p) if p > first + 1 => gaps.push(format!("source {src}: Plays at row {p}, menu starts at {first}")),
                    _ if under == 0 => gaps.push(format!("source {src}: nothing listed under Plays for {iname}")),
                    _ => {}
                }
            }
        }
        gaps.sort();
        gaps.dedup();
        println!("AUDIT GAPS:\n{}", gaps.join("\n"));
        assert!(gaps.is_empty(), "gaps:\n{}", gaps.join("\n"));
    }

    /// The grid is playable from the first frame: Teletype is chosen in the
    /// Grid app without ever having been opened, handing it the grid builds
    /// it, and with a scene that has no G ops it still shows (and runs)
    /// something instead of staying dark.
    #[test]
    fn handing_the_grid_to_an_unopened_teletype_builds_it_and_lights_the_grid() {
        let manifests: Vec<_> = shelved_manifests(&["teletype"]);
        let ctx = test_context(Arc::new(ModBus::new()));
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let grid = crate::apps::grid_kit::grid();
        assert!(grid.clients().contains(&"Teletype".to_string()), "declared from its manifest, before it is built");
        assert_eq!(grid.focus(), None, "declaring takes nothing");
        grid.set_focus("Teletype");
        for _ in 0..3 {
            for (_, app) in apps.iter_mut() {
                app.background_tick();
            }
        }
        let s = grid.snapshot();
        assert!(s.hint.is_some(), "Teletype was built and says how it uses the grid");
        // The first scene draws its own grid once the audio side has run its
        // init script (not in this test), and says so either way.
        assert!(s.hint.as_deref().is_some_and(|h| h.contains("draws this grid")), "{:?}", s.hint);
    }

    /// Drag and drop: a folder holding a manifest and a patch is a new
    /// instrument -- no code, no rebuild -- with its own name and mixer
    /// channel, and other apps can play it at once.
    #[test]
    fn a_cartridge_folder_is_a_new_playable_instrument() {
        let dir = std::env::temp_dir().join(format!("portamax-cartridges-{}", std::process::id()));
        let cart = dir.join("glass_keys");
        std::fs::create_dir_all(&cart).unwrap();
        std::fs::write(cart.join("patch.json"), include_str!("../assets/atlas/presets/evolving_glass.json")).unwrap();
        std::fs::write(
            cart.join("manifest.toml"),
            "id = \"glass_keys\"\nname = \"Glass Keys\"\nmodule = \"atlas\"\ncategory = \"instrument\"\naudio_outputs = [\"Glass Keys\"]\nnotes_in = true\ndata = \"patch.json\"\n",
        )
        .unwrap();
        let manifests = crate::manifest::discover(&dir);
        let ctx = test_context(Arc::new(ModBus::new()));
        let notes = ctx.get::<NoteBus>();
        let mixer = ctx.get::<MixerBus>();
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].0, "Glass Keys");
        let engine = crate::audio::new_engine(Arc::new(AtomicF32::new(1.0)));
        engine.add(apps[0].1.audio_processor().unwrap());
        let slot = notes.instrument_index("Glass Keys").expect("declared from the manifest");
        let mut keys = notes.register_source("test keys");
        keys.set_route(slot);
        keys.note_on(60, 100);
        let mut heard = 0.0f32;
        for _ in 0..200 {
            apps[0].1.background_tick();
            let mut out = [0.0f32; 1024];
            engine.process(&mut out, 2, 48_000.0);
            heard = heard.max(out.iter().fold(0.0, |m, x| m.max(x.abs())));
        }
        assert!(heard > 0.01, "the cartridge played the note ({heard})");
        assert!(mixer.names().iter().any(|n| n == "Glass Keys"), "with its own mixer channel");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Opening an app never starts sound by itself: until you play it or
    /// press F3, it's silent.
    #[test]
    fn no_app_plays_by_itself_when_opened() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let mut loud = Vec::new();
        for m in crate::manifest::discover(dir) {
            let ctx = test_context(Arc::new(ModBus::new()));
            let registry = Registry::new(ctx);
            let mut apps = registry.build(std::slice::from_ref(&m));
            let Some((name, app)) = apps.first_mut() else { continue };
            let engine = crate::audio::new_engine(Arc::new(AtomicF32::new(1.0)));
            engine.add(app.audio_processor().unwrap());
            app.on_enter();
            let mut peak = 0.0f32;
            for _ in 0..120 {
                app.tick(&crate::app::Input::default());
                app.background_tick();
                let mut out = [0.0f32; 1024];
                engine.process(&mut out, 2, 48_000.0);
                peak = peak.max(out.iter().fold(0.0, |a, x| a.max(x.abs())));
            }
            // (Plaits' idle engines leave a few thousandths of residue)
            if peak > 0.01 {
                loud.push(format!("{name} ({peak:.3})"));
            }
        }
        assert!(loud.is_empty(), "these play on open: {}", loud.join(", "));
    }
}

#[cfg(test)]
mod norns_grid_arc_tests {
    use super::*;
    use crate::apps::grid_kit;
    use crate::audio_bus::AudioBus;
    use crate::mixer_bus::MixerBus;
    use crate::modbus::ModBus;
    use crate::util::AtomicF32;
    use std::time::{Duration, Instant};

    fn wait(mut f: impl FnMut() -> bool) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(4) {
            if f() { return true; }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// The user's path: open Norns, run a grid script, then look at the Grid
    /// app. The Grid app must show the script's lights, and a key pressed on
    /// it must reach the script. Same for an arc script and the Arc app.
    #[test]
    fn a_norns_grid_script_lights_the_grid_app_and_an_arc_script_the_arc_app() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| ["norns", "grid", "arc"].contains(&m.id.as_str())).collect();
        assert_eq!(manifests.len(), 3);
        let ctx = super::manifest_contract_tests::test_context(Arc::new(ModBus::new()));
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let norns = apps.iter().position(|(n, _)| n == "Norns").unwrap();
        let grid_app = apps.iter().position(|(n, _)| n == "Grid").unwrap();
        let grid = grid_kit::grid();
        assert!(grid.clients().contains(&"Norns".to_string()), "Norns is declared as a grid client: {:?}", grid.clients());

        // Open Norns and run gridsteps.
        apps[norns].1.on_enter();
        let rows = apps[norns].1.slint_rows();
        let at = rows.iter().position(|(n, _, _)| n == "gridsteps").expect("gridsteps is listed");
        let mut steps = 0;
        while apps[norns].1.slint_selected() != at && steps < 400 {
            let d = if apps[norns].1.slint_selected() < at { 1 } else { -1 };
            apps[norns].1.tick(&crate::app::Input { navigation_steps: d, ..Default::default() });
            steps += 1;
        }
        apps[norns].1.tick(&crate::app::Input { knob1_press: true, ..Default::default() });
        let mut dsp = apps[norns].1.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 1024];
        assert!(wait(|| { dsp.process(&mut buf, 2, 48_000.0); apps[norns].1.tick(&Default::default()); grid.focus().as_deref() == Some("Norns") }), "running a grid script takes the grid; focus {:?}", grid.focus());
        assert!(wait(|| { apps[norns].1.tick(&Default::default()); grid.snapshot().leds.iter().any(|&l| l > 0) }), "the script lights the grid");

        // Home, then the Grid app: it shows Norns' lights, and a key reaches the script.
        apps[norns].1.on_exit();
        apps[grid_app].1.on_enter();
        apps[grid_app].1.tick(&Default::default());
        apps[norns].1.background_tick();
        assert_eq!(grid.focus().as_deref(), Some("Norns"), "entering the Grid app keeps Norns on the grid");
        let before = grid.snapshot().leds.clone();
        assert!(before.iter().any(|&l| l > 0));
        grid.press(0, 0, true);
        grid.press(0, 0, false);
        assert!(wait(|| { apps[norns].1.background_tick(); dsp.process(&mut buf, 2, 48_000.0); grid.snapshot().leds != before }), "a press on the Grid app changes what the script draws");

        // The arc: arcarp lights the Arc app's rings.
        drop(dsp);
        let arc = crate::apps::arc_kit::arc();
        apps[grid_app].1.on_exit();
        apps[norns].1.on_enter();
        apps[norns].1.toggle_running(); // F3 stops the script: back to the list
        let rows = apps[norns].1.slint_rows();
        let at = rows.iter().position(|(n, _, _)| n == "arcarp").expect("arcarp is listed");
        let cur = apps[norns].1.slint_selected() as i32;
        apps[norns].1.tick(&crate::app::Input { navigation_steps: at as i32 - cur, ..Default::default() });
        assert_eq!(apps[norns].1.slint_selected(), at, "a tap on a row lands on that row");
        apps[norns].1.tick(&crate::app::Input { knob1_press: true, ..Default::default() });
        let mut dsp = apps[norns].1.audio_processor().unwrap();
        assert!(wait(|| { dsp.process(&mut buf, 2, 48_000.0); apps[norns].1.tick(&Default::default()); arc.focus().as_deref() == Some("Norns") }), "an arc script takes the arc; focus {:?}", arc.focus());
        assert!(wait(|| { apps[norns].1.tick(&Default::default()); arc.snapshot().leds.iter().flatten().any(|&l| l > 0) }), "the script lights the arc");
        let _ = (Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), AtomicF32::new(0.0));
    }
}
