//! The device's bus wiring and app roles, shared by the Patch model: the
//! `Wiring` (buses an app is plugged through), the `Roles` read from the app
//! manifests, and helpers to find an app's audio source and mixer strip.

use crate::audio_bus::AudioBus;
use crate::manifest::AppManifest;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::NoteBus;
use std::sync::Arc;

pub const CV_TOOLS: &str = "CV Tools";

/// The roles apps can take in a rig, read from the manifests.
pub struct Roles {
    pub manifests: Vec<AppManifest>,
}

impl Roles {
    pub fn new(manifests: Vec<AppManifest>) -> Self {
        crate::patch::register_owners(&manifests);
        Self { manifests }
    }
    /// A runtime copy of an app joins the roles (its manifest names its own ports); gone again with `remove`.
    pub fn add(&mut self, m: AppManifest) {
        crate::patch::register_owners(std::slice::from_ref(&m));
        self.manifests.retain(|x| x.name != m.name);
        self.manifests.push(m);
    }
    pub fn remove(&mut self, name: &str) {
        self.manifests.retain(|x| x.name != name);
    }
    fn by_name(&self, name: &str) -> Option<&AppManifest> {
        self.manifests.iter().find(|m| m.name == name)
    }
    pub fn id_of(&self, name: &str) -> Option<&str> {
        self.by_name(name).map(|m| m.id.as_str())
    }
}

/// The buses an app is wired through.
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

/// The bus source output number `out` of `app` is: the name at that place in the app's manifest `audio_outputs`
/// (0 is the main output, and also what an old cable without an output number means). An output number the
/// manifest does not have, or a name that is not on the bus, gives `None`; for output 0 it falls back to the
/// app's first bus source, as before.
pub fn audio_source(audio: &AudioBus, roles: &Roles, app: &str, out: usize) -> Option<usize> {
    let names = audio.names();
    if let Some(name) = roles.by_name(app).and_then(|m| m.audio_outputs.get(out)) {
        if let Some(i) = names.iter().position(|n| n == name) {
            return Some(i);
        }
    }
    if out == 0 { audio_index(audio, app) } else { None }
}

pub fn mixer_index(mixer: &MixerBus, app: &str) -> Option<usize> {
    mixer.names().iter().position(|n| n == app)
}

/// The dry-send gate of the app's main audio source (see `SourceGate`): what the Mixer hears of it, apart from its cables.
pub fn source_gate(audio: &AudioBus, app: &str) -> Option<Arc<crate::audio_bus::SourceGate>> {
    audio_index(audio, app).and_then(|i| audio.gate(i))
}

#[cfg(test)]
mod dry_send_tests {
    use super::*;
    use crate::app::Input;
    use crate::patch::{Link, Patch};
    use crate::patch_stress::{plug, Rig};

    fn name_of(rig: &Rig, id: &str) -> String {
        rig.roles.manifests.iter().find(|m| m.id == id).map(|m| m.name.clone()).unwrap()
    }
    fn peak(v: &[f32]) -> f32 {
        v.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    /// Plays a held note on `src` for `blocks` blocks (all processors in rig order, as the mix does) and returns the
    /// peaks of: the source's published raw block, the source's output to the Mixer, the effect's output.
    fn play(rig: &mut Rig, procs: &mut [(String, Box<dyn crate::audio::AudioProcessor>)], src: &str, fx: &str, blocks: usize) -> (f32, f32, f32) {
        let (mut tap, mut dry, mut wet) = (0.0f32, 0.0f32, 0.0f32);
        let si = audio_index(&rig.w.audio, src).unwrap();
        for b in 0..blocks {
            let mut keys = Input::default();
            keys.midi_keys.0[60] = 100;
            for (n, a) in rig.apps.iter_mut() {
                a.tick(&if n == src { keys.clone() } else { Input::default() });
                a.background_tick();
            }
            for (n, p) in procs.iter_mut() {
                let mut out = vec![0.0f32; 1024];
                p.process(&mut out, 2, 48_000.0);
                if b >= blocks / 2 {
                    if n == src {
                        let t = peak(&rig.w.audio.peek(si).unwrap().lock().unwrap());
                        dry = dry.max(peak(&out));
                        tap = tap.max(t);
                        // The Mixer side of the source is exactly strip x dry send x the raw block (tanh in the mix aside).
                        let want = t * rig.w.mixer.level(mixer_index(&rig.w.mixer, src).unwrap()).unwrap().get() * source_gate(&rig.w.audio, src).unwrap().dry();
                        assert!((peak(&out) - want).abs() <= 0.02 * t.max(0.01) + 1e-4, "{src}: mixer side {} vs strip x raw {want}", peak(&out));
                    }
                    if n == fx {
                        wet = wet.max(peak(&out));
                    }
                }
            }
        }
        (tap, dry, wet)
    }

    fn rig_with_cable() -> (Rig, Patch, String, String, Vec<(String, Box<dyn crate::audio::AudioProcessor>)>) {
        let mut rig = Rig::new(Some(&["plaits", "clouds"]));
        let (src, fx) = (name_of(&rig, "plaits"), name_of(&rig, "clouds"));
        let mut p = Patch::new("T");
        p.add(&src);
        p.add(&fx);
        for (_, a) in rig.apps.iter_mut() {
            a.on_enter();
        }
        plug(&mut p, Link::Audio { from: src.clone(), to: fx.clone(), port: 0, out: 0 }, &mut rig).unwrap();
        // Below half Density the granulator seeds grains on a steady clock (above it, by chance): make it hear every time.
        for (n, a) in rig.apps.iter_mut() {
            if *n == fx {
                if let Some(i) = a.instrument_settings().iter().position(|s| s.label.contains("Density")) {
                    for _ in 0..40 {
                        a.adjust_setting(i, -1);
                    }
                }
            }
        }
        rig.apps.iter_mut().for_each(|(_, a)| a.on_enter());
        let procs = rig.apps.iter_mut().filter_map(|(n, a)| a.audio_processor().map(|p| (n.clone(), p))).collect();
        (rig, p, src, fx, procs)
    }

    /// The owner's bug: a source cabled into an effect had its Mixer strip pulled to 0 (and a strip at 0 or a duck
    /// scaled what the cable carried). The cable is the raw output at unity; only the DRY send leaves the Mixer.
    #[test]
    fn a_cable_into_an_effect_carries_the_raw_source_whatever_the_strip_does() {
        let (mut rig, _p, src, fx, mut procs) = rig_with_cable();
        let strip = |rig: &Rig, n: &str| rig.w.mixer.level(mixer_index(&rig.w.mixer, n).unwrap()).unwrap();
        assert_eq!(strip(&rig, &src).get(), 1.0, "patching does not move the source's strip");
        assert_eq!(strip(&rig, &fx).get(), 1.0, "the effect's own strip is normal");
        let gate = source_gate(&rig.w.audio, &src).unwrap();
        assert_eq!((gate.dry(), gate.feeds()), (0.0, 1.0 as u32), "the dry send is closed, one cable feeds an effect");
        let mut seen = vec![];
        for f in [1.0f32, 0.5, 0.0, 1.0] {
            strip(&rig, &src).set(f);
            let (tap, dry, wet) = play(&mut rig, &mut procs, &src, &fx, 120);
            seen.push((f, tap, dry, wet));
            assert_eq!(dry, 0.0, "only the effect is heard: the dry send is closed (strip {f})");
        }
        let (t0, w0) = (seen[0].1, seen[0].3);
        assert!(t0 > 0.05 && w0 > 0.001, "the source plays and the effect hears it: {seen:?}");
        for (f, tap, _, wet) in &seen {
            assert!((tap - t0).abs() < 0.02 * t0, "the cable at strip {f} is the raw level: {tap} vs {t0}");
            assert!(*wet > w0 * 0.3, "the effect output does not follow the source's strip {f}: {wet} vs {w0}");
        }
        assert_eq!(strip(&rig, &fx).get(), 1.0);
    }

    /// The dry send is its own control: opening it (SEND TO THE MIXER) brings the dry sound back at the strip's level
    /// beside the effect, and the cable stays at unity.
    #[test]
    fn the_dry_send_is_separate_from_the_cable() {
        let (mut rig, mut p, src, fx, mut procs) = rig_with_cable();
        let (tap_closed, dry, _) = play(&mut rig, &mut procs, &src, &fx, 120);
        assert_eq!(dry, 0.0);
        let mut mixer = crate::apps::mixer::MixerApp::new(Arc::new(crate::util::AtomicF32::new(1.0)), Arc::clone(&rig.w.mixer), Arc::new(crate::util::AtomicF32::new(1.0)), Arc::clone(&rig.w.audio));
        let rows = |m: &crate::apps::mixer::MixerApp| m.display_rows().into_iter().map(|(a, b, _)| format!("{a} {b}")).collect::<Vec<_>>().join("|");
        assert!(rows(&mixer).contains(&format!("{src}")) && rows(&mixer).contains("100% TO FX"), "the strip says it goes to the effect: {}", rows(&mixer));
        p.set_in_mixer(&src, true, &mut rig.apps, &rig.w);
        assert!(rows(&mixer).contains("100% +FX"), "dry send open beside the cable: {}", rows(&mixer));
        let _ = &mut mixer;
        let (tap_open, dry, wet) = play(&mut rig, &mut procs, &src, &fx, 120);
        assert!(dry > 0.05, "the dry sound is back in the Mixer: {dry}");
        assert!(tap_closed > 0.05 && tap_open > 0.05, "the cable carries the source either way");
        assert!(wet > 0.0);
        // Taking the cable away gives the source back to the Mixer with its dry send open.
        p.unlink(0, &mut rig.apps, &rig.w);
        let gate = source_gate(&rig.w.audio, &src).unwrap();
        assert_eq!((gate.dry(), gate.feeds()), (1.0, 0));
    }

    /// Chains, two feeders replacing each other, and a second cable from one source: the dry send follows the cables.
    #[test]
    fn the_dry_send_follows_the_number_of_cables_a_source_feeds() {
        let mut rig = Rig::new(Some(&["plaits", "clouds", "vector_filter", "warps"]));
        let (src, a, b, w) = (name_of(&rig, "plaits"), name_of(&rig, "clouds"), name_of(&rig, "vector_filter"), name_of(&rig, "warps"));
        let mut p = Patch::new("Chain");
        for n in [&src, &a, &b, &w] {
            p.add(n);
        }
        let cable = |f: &str, t: &str, port| Link::Audio { from: f.into(), to: t.into(), port, out: 0 };
        let state = |rig: &Rig, n: &str| {
            let g = source_gate(&rig.w.audio, n).unwrap();
            (g.dry(), g.feeds())
        };
        // source -> effect -> effect: each stage's dry sound leaves the Mixer; the last stage stays in it.
        plug(&mut p, cable(&src, &a, 0), &mut rig).unwrap();
        plug(&mut p, cable(&a, &b, 0), &mut rig).unwrap();
        assert_eq!(state(&rig, &src), (0.0, 1));
        assert_eq!(state(&rig, &a), (0.0, 1));
        assert_eq!(state(&rig, &b), (1.0, 0), "the end of the chain is heard");
        // One source into two effects: both cables are fed raw; removing one keeps the dry send closed.
        plug(&mut p, cable(&src, &w, 0), &mut rig).unwrap();
        assert_eq!(state(&rig, &src), (0.0, 2));
        let i = p.links.iter().position(|l| matches!(l, Link::Audio { to, .. } if *to == w)).unwrap();
        p.unlink(i, &mut rig.apps, &rig.w);
        assert_eq!(state(&rig, &src), (0.0, 1));
        // A second feeder into the same input replaces the first, which is heard again.
        plug(&mut p, cable(&b, &a, 0), &mut rig).unwrap();
        assert_eq!(state(&rig, &src), (1.0, 0), "the source that lost the effect is back in the Mixer");
        assert_eq!(state(&rig, &b), (0.0, 1));
        p.release_all(&mut rig.apps, &rig.w);
        assert_eq!(state(&rig, &b), (1.0, 0));
    }

    /// Table test: for every app that publishes audio, the block on the audio bus (what a cable into an effect carries)
    /// is the same whatever the app's own Mixer fader says, while the app's own output still follows the fader.
    #[test]
    fn the_cable_level_is_independent_of_the_source_fader_for_every_app() {
        // The apps that publish an audio source and make sound from held keys / pads alone. The ones that need a running
        // transport, a recorded loop or a tapped source (Ledger, Orca, Looper, Sinkhole) have the same test in their own module.
        let ids = [
            "plaits", "dexed", "june60", "analog_drums", "hydra", "mouth_drums", "bebot", "vistas", "arp", "peaks", "chordsmith", "tinkertone",
        ];
        let mut report = vec![];
        for id in ids {
            // (cable peak, own output peak) with the fader at each position; a fresh rig each time, so the runs start alike.
            let mut runs: Vec<(f32, f32, f32)> = vec![];
            let mut published = true;
            for f in [1.0f32, 0.25, 0.0] {
                let mut rig = Rig::new(Some(&[id]));
                let name = name_of(&rig, id);
                let Some(si) = audio_index(&rig.w.audio, &name) else {
                    published = false;
                    break;
                };
                rig.apps.iter_mut().for_each(|(_, a)| a.on_enter());
                let mut procs: Vec<(String, Box<dyn crate::audio::AudioProcessor>)> = rig.apps.iter_mut().filter_map(|(n, a)| a.audio_processor().map(|p| (n.clone(), p))).collect();
                rig.w.mixer.level(mixer_index(&rig.w.mixer, &name).unwrap()).unwrap().set(f);
                let (mut tap, mut own) = (0.0f32, 0.0f32);
                for b in 0..160usize {
                    let mut keys = Input::default();
                    keys.midi_keys.0[60] = 100;
                    keys.grid[(b / 5) % 16] = true;
                    for (n, a) in rig.apps.iter_mut() {
                        a.tick(&if *n == name { keys.clone() } else { Input::default() });
                        a.background_tick();
                    }
                    for (n, p) in procs.iter_mut() {
                        let mut out = vec![0.0f32; 1024];
                        p.process(&mut out, 2, 48_000.0);
                        if *n == name && b >= 40 {
                            own = own.max(peak(&out));
                            tap = tap.max(peak(&rig.w.audio.peek(si).unwrap().lock().unwrap()));
                        }
                    }
                }
                runs.push((f, tap, own));
            }
            if !published {
                report.push(format!("{id}: publishes no audio source"));
                continue;
            }
            let (t1, o1) = (runs[0].1, runs[0].2);
            let mut why = vec![];
            if t1 < 1e-3 || o1 < 1e-3 {
                why.push(format!("silent under test (cable {t1}, own {o1})"));
            }
            for (f, t, o) in &runs[1..] {
                if (t - t1).abs() > 0.03 * t1.max(1e-3) {
                    why.push(format!("cable follows the fader: {t} at {f} vs {t1} at 1.0"));
                }
                if *f == 0.0 && *o > 1e-4 {
                    why.push(format!("own output ignores the fader: {o} at 0"));
                }
                if *f == 0.25 && !(*o < o1 * 0.9) {
                    why.push(format!("own output ignores the fader: {o} at 0.25 vs {o1}"));
                }
            }
            if !why.is_empty() {
                report.push(format!("{id}: {}", why.join("; ")));
            }
        }
        let bad: Vec<_> = report.iter().filter(|r| !r.contains("publishes no audio")).collect();
        assert!(bad.is_empty(), "{bad:#?}");
        eprintln!("{report:#?}");
    }

    /// A source saved with its dry send cut, and a patch reopened, behave the same: the cut is applied to the gate.
    #[test]
    fn a_saved_cut_closes_the_dry_send_and_leaves_the_strip_alone() {
        let mut rig = Rig::new(Some(&["plaits"]));
        let src = name_of(&rig, "plaits");
        let mut p = Patch::new("Cut");
        p.add(&src);
        for (_, a) in rig.apps.iter_mut() {
            a.on_enter();
        }
        p.set_in_mixer(&src, false, &mut rig.apps, &rig.w);
        let g = source_gate(&rig.w.audio, &src).unwrap();
        assert_eq!(g.dry(), 0.0);
        assert_eq!(rig.w.mixer.level(mixer_index(&rig.w.mixer, &src).unwrap()).unwrap().get(), 1.0);
        p.set_in_mixer(&src, true, &mut rig.apps, &rig.w);
        assert_eq!(g.dry(), 1.0);
    }
}
