//! The on-screen TRIGGER / GATE button (`docs/TRIGGER_BUTTONS.md`).
//!
//! An envelope, a function generator, a trigger-driven voice has a Gate or Trig jack on the modulation bus and
//! nothing on the device to press. This is the button: it takes the free key of the F bar (F3 when the app has no
//! transport action, else F2 when it has no pad-layer / MIDI-ARM action), so it is always as big as an F key
//! (200 x 48 px) and never over a control, and the same slot is the hardware key.
//!
//! Hold = gate high for as long as it is held; a tap = a trigger (the gate stays up at least `MIN_HIGH`, so the
//! once-per-block jack reading cannot miss it). It writes the REAL jack: a `ModCable` on the app's own input
//! ("ADSR: Gate"), exactly what a patch cable or another app's output does, so the engine reads it through the same
//! `GateJack` as an external source. Nothing is drawn that the engine did not receive.

use crate::modbus::{ModBus, ModCable};
use std::time::{Duration, Instant};

/// A gate shorter than this is stretched to it: the jacks are read once per audio block (about 10 ms).
pub const MIN_HIGH: Duration = Duration::from_millis(60);
/// The level written to a gate that is up (the jacks fire through 0.5).
pub const HIGH: f32 = 1.0;

/// One app's button: which jacks it drives and what it is called.
pub struct TriggerSpec {
    /// The app's name as the launcher shows it (`apps/<id>/manifest.toml` `name`).
    pub app: &'static str,
    pub label: &'static str,
    /// Mod inputs written together (Peaks: both processors).
    pub ports: &'static [&'static str],
}

const fn t(app: &'static str, label: &'static str, ports: &'static [&'static str]) -> TriggerSpec {
    TriggerSpec { app, label, ports }
}

/// Every app with a button. The audit and the reasons for the apps without one are in `docs/TRIGGER_BUTTONS.md`.
pub const SPECS: &[TriggerSpec] = &[
    // Envelopes, function generators, trigger tools.
    t("ADSR", "GATE", &["ADSR: Gate"]),
    t("Peaks", "TRIG", &["Peaks: Trig A", "Peaks: Trig B"]),
    t("Stages", "TRIG", &["Stages: Trig"]),
    t("Tides", "TRIG", &["Tides: Trig"]),
    t("Tides 1", "TRIG", &["Tides 1: Trig"]),
    t("Kinks", "TRIG", &["Kinks: Trig"]),
    t("Chance", "CLOCK", &["Chance: Clock 1", "Chance: Clock 2"]),
    t("Scale Snap", "SAMPLE", &["Scale Snap: Sample"]),
    t("Contour", "FIRE", &["Contour: Trig"]),
    // Drum and voice modules (their Trig jack strikes the voice).
    t("Analog Drums", "KICK", &["Analog Drums: BD Trig"]),
    t("Atlas", "TRIG", &["Atlas: Trig"]),
    t("Wisp", "TRIG", &["Wisp: Trig"]),
    t("Braids", "TRIG", &["Braids: Trig"]),
    t("Chop", "TRIG", &["Chop: Trig"]),
    t("Clouds", "TRIG", &["Clouds: Trig"]),
    t("Constellation", "TRIG", &["Constellation: Trig"]),
    t("Dexed", "TRIG", &["Dexed: Trig"]),
    t("Dream", "TRIG", &["Dream: Trig"]),
    t("Elements", "TRIG", &["Elements: Trig"]),
    t("Hydra", "TRIG", &["Hydra: Trig"]),
    t("June-60", "TRIG", &["June-60: Trig"]),
    t("Orbit", "TRIG", &["Orbit: Trig"]),
    t("Plaits", "TRIG", &["Plaits: Trig"]),
    t("Rev2", "TRIG", &["Rev2: Trig"]),
    t("Rings", "TRIG", &["Rings: Trig"]),
    t("Slicer", "TRIG", &["Slicer: Trig"]),
    t("SoundFont", "TRIG", &["SoundFont: Trig"]),
    t("Starlab", "TRIG", &["Starlab: Trig"]),
    t("Swarm", "TRIG", &["Swarm: Trig"]),
    t("Theremin", "GATE", &["Theremin: Trig"]),
    t("Tinkertone", "TRIG", &["Tinkertone: Trig"]),
    t("Trellis", "TRIG", &["Trellis: Trig"]),
    t("Vistas", "TRIG", &["Vistas: Trig"]),
];

pub fn spec_for(app_name: &str) -> Option<&'static TriggerSpec> {
    SPECS.iter().find(|s| s.app == app_name)
}

/// Which F key (0-based: 1 = F2, 2 = F3) carries the button, given what the app already puts on them.
pub fn slot(has_transport_action: bool, f2_taken: bool) -> Option<usize> {
    if !has_transport_action { Some(2) } else if !f2_taken { Some(1) } else { None }
}

/// The button's state: the cables it holds on the shown app's jacks and the gate it is writing.
#[derive(Default)]
pub struct TriggerButton {
    app: Option<usize>,
    cables: Vec<ModCable>,
    down_at: Option<Instant>,
    /// The gate stays up until then once the finger is off (the minimum length).
    hold_until: Option<Instant>,
    held: bool,
    high: bool,
}

impl TriggerButton {
    /// The app on screen and its button (None = no button): takes the cables, lets go of the previous app's.
    pub fn select(&mut self, modbus: &ModBus, app: Option<usize>, spec: Option<&TriggerSpec>) {
        let key = spec.and(app);
        if key == self.app && (spec.is_none() || !self.cables.is_empty()) { return; }
        self.release_all();
        self.app = key;
        if let Some(spec) = spec {
            self.cables = spec.ports.iter().filter_map(|p| modbus.index_of(p).and_then(|i| modbus.cable(i))).collect();
        }
    }
    fn release_all(&mut self) {
        for c in &self.cables { c.set(0.0); }
        self.cables.clear();
        self.down_at = None;
        self.hold_until = None;
        self.held = false;
        self.high = false;
    }
    /// A finger / mouse went down (`true`) or up (`false`) on the button.
    pub fn set_held(&mut self, held: bool, now: Instant) {
        if held == self.held { return; }
        self.held = held;
        if held { self.down_at = Some(now); self.hold_until = None; } else if let Some(t) = self.down_at.take() { self.hold_until = Some(t + MIN_HIGH); }
    }
    /// A key press with no release to follow (the F key on a keyboard or controller): a trigger.
    pub fn tap(&mut self, now: Instant) {
        self.held = false;
        self.down_at = None;
        self.hold_until = Some(now + MIN_HIGH);
    }
    /// Once per UI tick: writes the gate to the jacks (written every tick while up, so the jack counts as patched).
    pub fn update(&mut self, now: Instant) {
        let up = self.held || self.hold_until.is_some_and(|t| now < t);
        if !up { self.hold_until = None; }
        if up || self.high {
            let v = if up { HIGH } else { 0.0 };
            for c in &self.cables { c.set(v); }
        }
        self.high = up;
    }
    /// The gate is up (the button is drawn lit).
    pub fn is_high(&self) -> bool { self.high }
    pub fn ports_held(&self) -> usize { self.cables.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_free_f_key_is_f3_then_f2() {
        assert_eq!(slot(false, true), Some(2));
        assert_eq!(slot(false, false), Some(2));
        assert_eq!(slot(true, false), Some(1));
        assert_eq!(slot(true, true), None);
    }

    #[test]
    fn a_tap_is_stretched_to_the_minimum_and_a_hold_follows_the_finger() {
        let modbus = ModBus::new();
        modbus.declare("Test", "Test: Gate");
        let h = modbus.register("Test: Gate");
        let spec = TriggerSpec { app: "Test", label: "GATE", ports: &["Test: Gate"] };
        let mut b = TriggerButton::default();
        b.select(&modbus, Some(0), Some(&spec));
        assert_eq!(b.ports_held(), 1);
        let t0 = Instant::now();
        b.set_held(true, t0);
        b.update(t0);
        assert!(h.get() >= 0.5 && b.is_high());
        // let go after 5 ms: still up until MIN_HIGH
        b.set_held(false, t0 + Duration::from_millis(5));
        b.update(t0 + Duration::from_millis(10));
        assert!(h.get() >= 0.5, "stretched");
        b.update(t0 + Duration::from_millis(70));
        assert_eq!(h.get(), 0.0);
        assert!(!b.is_high());
        // hold for a second: high all along
        b.set_held(true, t0 + Duration::from_secs(1));
        b.update(t0 + Duration::from_millis(1900));
        assert!(h.get() >= 0.5);
        b.set_held(false, t0 + Duration::from_millis(2000));
        b.update(t0 + Duration::from_millis(2001));
        assert_eq!(h.get(), 0.0, "a long hold ends with the finger");
        // a key tap
        b.tap(t0 + Duration::from_secs(3));
        b.update(t0 + Duration::from_millis(3010));
        assert!(h.get() >= 0.5);
        b.update(t0 + Duration::from_millis(3100));
        assert_eq!(h.get(), 0.0);
        // another app on screen lets go of the jacks
        b.set_held(true, t0 + Duration::from_secs(4));
        b.update(t0 + Duration::from_secs(4));
        b.select(&modbus, Some(1), None);
        assert_eq!(h.get(), 0.0);
        assert_eq!(b.ports_held(), 0);
    }

    // ---- the real engines ----------------------------------------------------------------------------------------

    /// Apps whose button cannot be proven to make sound in a bare test build, with the reason (they still get the
    /// jack wiring check below).
    const SILENT_BARE: &[(&str, &str)] = &[
        ("Stages", "free-runs from its default segment setup, so the gate shows no step in a bare build"),
        ("Tides", "free-running LFO by default; the gate only retriggers a running cycle"),
        ("Tides 1", "free-running LFO by default; the gate only retriggers a running cycle"),
        ("Kinks", "a CV processor: the gate input only feeds the logic section, which has no input patched"),
        ("Scale Snap", "samples its input, and nothing is patched to it in the bare build"),
        ("Chop", "needs a loaded sample or audio input to produce sound"),
        ("Clouds", "granulates the audio input, none in a bare build"),
        ("Constellation", "plays loaded content, none in a bare build"),
        ("Dream", "plays loaded content, none in a bare build"),
        ("Slicer", "needs a loaded sample"),
        ("SoundFont", "needs a loaded .sf2"),
        ("Starlab", "needs loaded content"),
        ("Swarm", "granulates the audio input, none in a bare build"),
        ("Vistas", "proven alone (0.19 -> 0.32) but its scape is process-wide state that other tests in the same run stop, so the quiet/held difference is not stable in the full suite"),
    ];

    fn manifest_inputs(name: &str) -> Vec<String> {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        crate::manifest::discover(dir).into_iter().find(|m| m.name == name).map(|m| m.mod_inputs.clone()).unwrap_or_default()
    }

    #[test]
    fn every_listed_port_is_a_real_gate_or_trigger_input_of_that_app() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        for spec in SPECS {
            let m = manifests.iter().find(|m| m.name == spec.app).unwrap_or_else(|| panic!("no app named {}", spec.app));
            for port in spec.ports {
                assert!(m.mod_inputs.iter().any(|i| i == port), "{}: {port:?} is not one of its mod inputs", spec.app);
            }
            assert!(spec.label.len() <= 8, "{}: label {:?} does not fit an F key", spec.app, spec.label);
        }
        let _ = manifest_inputs("ADSR");
        let mut names: Vec<&str> = SPECS.iter().map(|s| s.app).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), SPECS.len(), "one button per app");
    }

    /// Loudest audio sample and highest value on any of the app's own modulation outputs over `blocks` blocks.
    fn run(app: &mut Box<dyn crate::app::App>, proc: &mut Box<dyn crate::audio::AudioProcessor>, modbus: &ModBus, prefix: &str, blocks: usize, mut each: impl FnMut()) -> (f32, f32) {
        let sources: Vec<usize> = modbus.source_names().iter().enumerate().filter(|(_, n)| n.starts_with(prefix)).map(|(i, _)| i).collect();
        let (mut peak, mut cv) = (0.0f32, 0.0f32);
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..blocks {
            each();
            app.tick(&crate::app::Input::default());
            app.background_tick();
            buf.fill(0.0);
            proc.process(&mut buf, 2, 48_000.0);
            peak = peak.max(buf.iter().fold(0.0f32, |m, x| m.max(x.abs())));
            for &i in &sources { cv = cv.max(modbus.peek_source(i).abs()); }
        }
        (peak, cv)
    }

    #[test]
    fn pressing_the_button_drives_the_real_engine_of_every_app_that_has_one() {
        use crate::registry::{manifest_contract_tests::test_context, Registry};
        use std::sync::Arc;
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let (mut bad, mut proven) = (Vec::new(), Vec::new());
        let only = std::env::var("PORTAMAX_TRIGGER_ONLY").ok();
        for spec in SPECS {
            if only.as_deref().is_some_and(|o| o != spec.app) { continue; }
            // A fresh bus and a fresh registry per app: nothing else is sounding.
            let modbus = Arc::new(ModBus::new());
            let registry = Registry::new(test_context(Arc::clone(&modbus)));
            let mut apps = registry.build(&manifests);
            let Some(idx) = apps.iter().position(|(n, _)| n == spec.app) else { bad.push(format!("{}: not installed", spec.app)); continue };
            let (_, app) = &mut apps[idx];
            app.on_enter();
            let Some(mut proc) = app.audio_processor() else { bad.push(format!("{}: no audio processor", spec.app)); continue };
            let prefix = format!("{}:", spec.app);
            // Settle, then listen with nothing pressed.
            run(app, &mut proc, &modbus, &prefix, 20, || {});
            let (quiet_peak, quiet_cv) = run(app, &mut proc, &modbus, &prefix, 30, || {});
            // Press and hold it: the cables are real cables on the app's own inputs.
            let mut b = TriggerButton::default();
            b.select(&modbus, Some(idx), Some(spec));
            if b.ports_held() != spec.ports.len() { bad.push(format!("{}: only {} of {} jacks could be held", spec.app, b.ports_held(), spec.ports.len())); continue; }
            b.set_held(true, Instant::now());
            let (peak, cv) = run(app, &mut proc, &modbus, &prefix, 60, || b.update(Instant::now()));
            b.set_held(false, Instant::now());
            b.update(Instant::now() + Duration::from_secs(1));
            if SILENT_BARE.iter().any(|(a, _)| *a == spec.app) { continue; }
            if peak > quiet_peak * 1.5 + 1e-4 || cv > quiet_cv + 0.02 {
                proven.push(format!("{} (audio {quiet_peak:.4}->{peak:.4}, cv {quiet_cv:.2}->{cv:.2})", spec.app));
            } else {
                bad.push(format!("{}: the gate changed nothing (audio {quiet_peak:.5}->{peak:.5}, cv {quiet_cv:.3}->{cv:.3})", spec.app));
            }
        }
        eprintln!("TRIGGER proven on {} apps:\n  {}", proven.len(), proven.join("\n  "));
        assert!(bad.is_empty(), "{} buttons did not drive their engine:\n{}", bad.len(), bad.join("\n"));
    }
}
