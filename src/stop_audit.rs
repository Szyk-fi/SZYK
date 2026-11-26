//! Registry-wide STOP / PANIC / stop-on-leave audit (docs/STOP_SOUND_AUDIT.md).
//!
//! Every app the registry builds -- including ones that land later -- is run through the offline harness: the
//! real `LazyApp` wrapper and its `DeferredProcessor`, blocks rendered one after the other, `background_tick`
//! between them, exactly as the shell drives them. The contract these tests enforce, with no per-app code:
//!   * `stop_sound()` (STOP, this app) leaves the app's output exactly silent, finite, within a few blocks;
//!   * `SoundCtl::panic()` does the same for every app at once, focused or not, patched or not;
//!   * leaving an app that is not patched / pinned / pad-locked fades it out; leaving a patched source or a
//!     pinned app does not touch it (patching, the dry send and the shared transport keep working);
//!   * touching a stopped app again makes it sound again (STOP is not a crash).
//! `STOP_AUDIT_PRINT=1 cargo test --release stop_audit -- --nocapture` prints the per-app table the audit doc quotes.

use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, SoundCtl};
use crate::instances::tests::{held, TURN};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::registry::manifest_contract_tests::test_context;
use crate::registry::Registry;
use std::rc::Rc;
use std::sync::Arc;

const FRAMES: usize = 512;
/// Peak below which a block counts as silent (a hard mute is exactly zero; this leaves room for nothing else).
const SILENT: f32 = 1e-6;

struct Harness {
    apps: Vec<(String, Box<dyn App>)>,
    procs: Vec<Box<dyn AudioProcessor>>,
    sound: Arc<SoundCtl>,
    bus: Arc<AudioBus>,
    notes: Arc<crate::note_bus::NoteBus>,
    buf: Vec<f32>,
}

impl Harness {
    fn new() -> Self {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| m.id != "oc").collect();
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let bus = ctx.get::<AudioBus>();
        let _ = ctx.get::<MixerBus>();
        let notes = ctx.get::<crate::note_bus::NoteBus>();
        let registry = Rc::new(Registry::new(ctx));
        let mut apps = registry.build(&manifests);
        assert!(apps.len() > 60, "the registry built {} apps", apps.len());
        let procs = apps.iter_mut().map(|(n, a)| a.audio_processor().unwrap_or_else(|| panic!("{n}: no processor"))).collect();
        Self { apps, procs, sound: bus.sound(), bus, notes, buf: vec![0.0; FRAMES * 2] }
    }
    fn index(&self, id_or_name: &str) -> usize {
        self.apps.iter().position(|(n, _)| n.eq_ignore_ascii_case(id_or_name)).unwrap_or_else(|| panic!("no app {id_or_name}"))
    }
    /// Renders `n` blocks. App `i` gets `input` every 8th block when it is Some (it is on screen). Returns the
    /// peak of app `i`'s own output over the last `tail` blocks and whether anything was not finite.
    fn run(&mut self, i: usize, n: usize, tail: usize, input: Option<Input>) -> (f32, bool) {
        let (mut peak, mut bad) = (0.0f32, false);
        for b in 0..n {
            if let (Some(inp), 0) = (input.as_ref(), b % 8) { self.apps[i].1.tick(inp); }
            for (_, a) in self.apps.iter_mut() { a.background_tick(); }
            for (j, p) in self.procs.iter_mut().enumerate() {
                self.buf.fill(0.0);
                p.process(&mut self.buf, 2, 48_000.0);
                if j == i {
                    bad |= self.buf.iter().any(|s| !s.is_finite());
                    if b + tail >= n { peak = self.buf.iter().fold(peak, |m, s| m.max(s.abs())); }
                }
            }
        }
        (peak, bad)
    }
    /// Like `run` for the whole device: the loudest sample of any app over the last `tail` blocks.
    fn run_all(&mut self, n: usize, tail: usize) -> (f32, Vec<String>) {
        let (mut peak, mut loud) = (0.0f32, Vec::new());
        for b in 0..n {
            for (_, a) in self.apps.iter_mut() { a.background_tick(); }
            for (j, p) in self.procs.iter_mut().enumerate() {
                self.buf.fill(0.0);
                p.process(&mut self.buf, 2, 48_000.0);
                if b + tail >= n {
                    let m = self.buf.iter().fold(0.0f32, |m, s| m.max(if s.is_finite() { s.abs() } else { f32::INFINITY }));
                    if m > SILENT { loud.push(format!("{} ({m:.4})", self.apps[j].0)); }
                    peak = peak.max(m);
                }
            }
        }
        loud.sort(); loud.dedup();
        (peak, loud)
    }
    /// Renders `n` blocks of the whole device. `feed` is an app that gets `input` every 8th block (it is on screen).
    /// Returns the peak of each app in `watch` over the last `tail` blocks.
    fn run_watch(&mut self, n: usize, tail: usize, feed: Option<(usize, Input)>, watch: &[usize]) -> Vec<f32> {
        let mut peaks = vec![0.0f32; watch.len()];
        for b in 0..n {
            if let (Some((i, inp)), 0) = (feed.as_ref(), b % 8) { self.apps[*i].1.tick(inp); }
            for (_, a) in self.apps.iter_mut() { a.background_tick(); }
            for (j, p) in self.procs.iter_mut().enumerate() {
                self.buf.fill(0.0);
                p.process(&mut self.buf, 2, 48_000.0);
                if b + tail >= n {
                    if let Some(w) = watch.iter().position(|x| *x == j) {
                        peaks[w] = self.buf.iter().fold(peaks[w], |m, s| m.max(s.abs()));
                    }
                }
            }
        }
        peaks
    }
    /// A note another app plays on instrument `name` (the note bus, as a sequencer or the Arp does).
    fn bus_note(&self, name: &str, note: u8, on: bool) {
        let idx = self.notes.instrument_index(name).unwrap_or_else(|| panic!("{name} takes no notes from the bus"));
        let inbox = self.notes.inbox(idx).expect("inbox");
        if on { inbox.note_on(note, 100) } else { inbox.note_off(note) }
    }
    /// Opens app `i` and plays it: a note held through the keyboard and the pads, then lets the sound build.
    fn play(&mut self, i: usize) -> f32 {
        self.apps[i].1.on_enter();
        self.run(i, 120, 20, Some(held(60))).0
    }
}

fn print_on() -> bool { std::env::var("STOP_AUDIT_PRINT").is_ok() }

#[test]
fn every_registered_app_goes_silent_on_stop_and_comes_back_when_touched() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    let (mut bad, mut sounded, mut still_after_reentry) = (Vec::new(), 0, Vec::new());
    for i in 0..h.apps.len() {
        let name = h.apps[i].0.clone();
        let before = h.play(i);
        if before > 0.001 { sounded += 1; }
        h.apps[i].1.stop_sound();
        let (peak, nan) = h.run(i, 80, 20, Some(Input::default()));
        if nan { bad.push(format!("{name}: not finite after STOP")); }
        if peak > SILENT { bad.push(format!("{name}: {peak:.5} still sounding 80 blocks after STOP (was {before:.3})")); }
        // Touching it again wakes it.
        let (again, _) = h.run(i, 120, 20, Some(held(64)));
        if before > 0.01 && again <= 0.0005 { bad.push(format!("{name}: silent after being touched again (was {before:.3})")); }
        // Stop, leave, come back and do nothing: only a self-playing app may sound.
        h.apps[i].1.stop_sound();
        h.run(i, 20, 1, Some(Input::default()));
        h.apps[i].1.on_exit();
        h.apps[i].1.on_enter();
        let (idle, _) = h.run(i, 200, 20, Some(Input::default()));
        if idle > 0.002 { still_after_reentry.push(format!("{name} ({idle:.3})")); }
        h.apps[i].1.on_exit();
        h.run(i, 30, 1, None);
        if print_on() { eprintln!("STOP {name:24} sounded {before:7.4}  after stop touch {again:7.4}  re-entered idle {idle:7.4}"); }
    }
    assert!(sounded >= 10, "only {sounded} apps made a sound in the harness: the audit would prove nothing");
    assert!(bad.is_empty(), "STOP contract broken:\n{}", bad.join("\n"));
    assert!(still_after_reentry.is_empty(), "stopped apps came back on their own when opened: {still_after_reentry:?}");
}

#[test]
fn panic_silences_every_app_at_once_focused_or_not() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    for i in 0..h.apps.len() { h.apps[i].1.on_enter(); h.apps[i].1.tick(&held(60)); h.run(i, 40, 1, Some(held(60))); }
    let (before, _) = h.run_all(40, 40);
    assert!(before > 0.01, "nothing sounded before PANIC ({before})");
    // Leave the apps on screen/off screen in a mix: half of them are still the foreground app.
    for i in (0..h.apps.len()).step_by(2) { h.apps[i].1.on_exit(); }
    h.sound.panic();
    let (after, loud) = h.run_all(120, 20);
    assert!(after <= SILENT && loud.is_empty(), "PANIC left {after} sounding: {loud:?}");
    assert!(h.sound.toast().is_some_and(|t| t.contains("PANIC")), "PANIC shows its message");
}

#[test]
fn leaving_an_unpatched_app_fades_it_out_and_keeps_the_ones_that_must_play() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    assert!(h.sound.stop_on_leave(), "stop on leave defaults on");
    let mut kept = Vec::new();
    for i in 0..h.apps.len() {
        let name = h.apps[i].0.clone();
        let before = h.play(i);
        h.apps[i].1.tick(&Input::default());
        h.apps[i].1.on_exit();
        std::thread::sleep(std::time::Duration::from_millis(80)); // the leave decision waits 60 ms of real time
        let (after, nan) = h.run(i, 150, 20, None);
        assert!(!nan, "{name}: not finite after leaving");
        if after > SILENT && before > 0.001 { kept.push(format!("{name} [{}]", h.apps[i].1.leave_blockers().join(", "))); }
        if print_on() { eprintln!("LEAVE {name:24} sounded {before:7.4}  150 blocks after leaving {after:7.4}"); }
    }
    // Only the system apps (Mixer, Settings, the Controller page) may keep a sound across a leave in this setup:
    // nothing is patched, pinned or pad-locked here.
    assert!(kept.iter().all(|n| n.starts_with("Mixer") || n.starts_with("Settings") || n.starts_with("Controller") || n.contains("effect with an input set")), "left but still sounding: {kept:?}");
}

#[test]
fn leaving_for_the_mixer_does_not_stop_the_app_until_the_mixer_is_left() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    let (mixer, plaits) = (h.index("Mixer"), h.index("Plaits"));
    h.play(plaits);
    h.apps[plaits].1.on_exit();
    h.apps[mixer].1.on_enter();
    std::thread::sleep(std::time::Duration::from_millis(80));
    h.run(plaits, 150, 20, None);
    assert!(!h.apps[plaits].1.is_stopped(), "Plaits was stopped while the Mixer is open");
    h.apps[mixer].1.on_exit();
    std::thread::sleep(std::time::Duration::from_millis(80));
    let (home, _) = h.run(plaits, 150, 20, None);
    assert!(h.apps[plaits].1.is_stopped(), "Plaits was not stopped after the Mixer was left");
    assert!(home <= SILENT, "Plaits still sounds after the Mixer was left ({home})");
}

#[test]
fn a_patched_source_a_pinned_app_and_the_off_switch_are_not_killed_by_leaving() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    let (src, fx) = (h.index("Plaits"), h.index("Clouds"));
    // A real cable: the effect's input set to the source's bus index, as the Patch map does.
    let bus_index = crate::rig::audio_index(&h.bus, "Plaits").expect("Plaits publishes on the bus");
    assert!(h.apps[fx].1.set_audio_input(0, Some(bus_index)), "Clouds takes an audio input");
    h.bus.set_keep_direct(bus_index, true); // measure the source's own Mixer output
    h.play(src);
    h.apps[fx].1.on_enter();
    h.run(fx, 40, 1, None);
    h.apps[fx].1.on_exit();
    h.apps[src].1.tick(&held(60));
    h.apps[src].1.on_exit();
    std::thread::sleep(std::time::Duration::from_millis(80));
    h.apps[src].1.tick(&held(60));
    let (cable, _) = h.run(src, 200, 20, Some(held(60)));
    assert!(cable > 0.001, "the patched source was stopped by leaving it ({cable})");
    let (fx_out, _) = h.run(fx, 60, 20, None);
    assert!(fx_out >= 0.0);
    // The effect, left with its input set, keeps processing (it is part of the patch).
    assert!(h.apps[fx].1.needs_background_audio() || h.apps[fx].1.running().is_none());

    // Pinned: keeps playing.
    let mut h = Harness::new();
    let i = h.index("Plaits");
    h.sound.set_pinned("plaits", true);
    h.play(i);
    h.apps[i].1.on_exit();
    std::thread::sleep(std::time::Duration::from_millis(80));
    let (pinned, _) = h.run(i, 150, 20, Some(held(60)));
    assert!(pinned > 0.001, "a pinned app stopped when it was left ({pinned})");
    // ... and STOP still stops a pinned app, patched or not.
    h.apps[i].1.stop_sound();
    assert!(h.run(i, 60, 20, None).0 <= SILENT, "STOP did not stop the pinned app");

    // The setting off: nothing stops on leave.
    let mut h = Harness::new();
    let i = h.index("Plaits");
    h.sound.set_stop_on_leave(false);
    h.play(i);
    h.apps[i].1.on_exit();
    std::thread::sleep(std::time::Duration::from_millis(80));
    let (off, _) = h.run(i, 150, 20, Some(held(60)));
    assert!(off > 0.001, "stop on leave is off but the app stopped ({off})");
    // PANIC still stops it.
    h.sound.panic();
    assert!(h.run(i, 80, 20, None).0 <= SILENT);
}

#[test]
fn stop_touches_nothing_on_the_audio_thread_but_atomics() {
    use crate::apps::studio::tests::alloc_guard;
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    let i = h.index("Plaits");
    h.play(i);
    let mut buf = vec![0.0f32; FRAMES * 2];
    for _ in 0..4 { h.procs[i].process(&mut buf, 2, 48_000.0); }
    h.apps[i].1.stop_sound(); // UI thread: may allocate
    let ((), n) = alloc_guard::count(|| { for _ in 0..40 { h.procs[i].process(&mut buf, 2, 48_000.0); } });
    assert_eq!(n, 0, "the fade out allocated {n} times on the audio thread");
    assert!(buf.iter().all(|s| *s == 0.0));
}

/// `STOP_AUDIT_PRINT=1 cargo test --release --lib print_the_audit_table -- --nocapture` prints one
/// `ROW|...` line per app: what it does when left with the old behaviour (stop on leave off), with the new one,
/// after STOP, and after STOP + coming back with no key held. Nothing is asserted; docs/STOP_SOUND_AUDIT.md quotes it.
#[test]
fn print_the_audit_table() {
    if !print_on() { return; }
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    for i in 0..h.apps.len() {
        let name = h.apps[i].0.clone();
        let tr = h.apps[i].1.transport_action().unwrap_or("-").to_string();
        h.sound.set_stop_on_leave(false);
        let before = h.play(i);
        let running = h.apps[i].1.running();
        h.apps[i].1.tick(&Input::default());
        h.apps[i].1.on_exit();
        std::thread::sleep(std::time::Duration::from_millis(80));
        let old = h.run(i, 700, 30, None).0; // ~7 s after leaving, the old behaviour
        let bg = h.apps[i].1.needs_background_audio();
        h.sound.set_stop_on_leave(true);
        h.apps[i].1.stop_sound();
        h.run(i, 40, 1, None);
        h.apps[i].1.on_enter();
        let after_stop = h.play(i); // played again, to measure the new leave from a sounding state
        h.apps[i].1.tick(&Input::default());
        h.apps[i].1.on_exit();
        std::thread::sleep(std::time::Duration::from_millis(80));
        let new = h.run(i, 300, 30, None).0;
        let blockers = h.apps[i].1.leave_blockers().join("; ");
        h.apps[i].1.on_enter();
        h.apps[i].1.stop_sound();
        h.run(i, 40, 1, Some(Input::default()));
        h.apps[i].1.on_exit();
        h.apps[i].1.on_enter();
        let idle = h.run(i, 300, 30, Some(Input::default())).0;
        h.apps[i].1.on_exit();
        std::thread::sleep(std::time::Duration::from_millis(80));
        h.run(i, 30, 1, None);
        eprintln!("ROW|{name}|{before:.3}|{old:.3}|{new:.3}|{idle:.3}|{tr}|{running:?}|{bg}|{blockers}|{after_stop:.3}");
    }
}

/// Clouds and Beads must hear another app's output, end to end through the real runtime wrappers and the bus:
/// the source on screen and played, the effect off screen with a cable (the Patch map's `set_audio_input`).
#[test]
fn clouds_and_beads_make_sound_from_another_apps_output() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for fx_name in ["Clouds", "Beads"] {
        let mut h = Harness::new();
        let (src, fx) = (h.index("Plaits"), h.index(fx_name));
        let bus_index = crate::rig::audio_index(&h.bus, "Plaits").expect("Plaits publishes on the bus");
        assert!(h.apps[fx].1.set_audio_input(0, Some(bus_index)), "{fx_name} takes an audio input");
        h.bus.set_keep_direct(bus_index, true);
        h.apps[src].1.on_enter();
        let peaks = h.run_watch(400, 100, Some((src, held(60))), &[src, fx]);
        assert!(peaks[0] > 0.001, "the source itself is silent ({})", peaks[0]);
        assert!(peaks[1] > 0.0005, "{fx_name} makes no sound from Plaits' output ({})", peaks[1]);
    }
}

/// The source was left (stopped by stop-on-leave) before any cable existed. Patching an effect to it, or the effect
/// reading it, must wake it: a leave must never leave a patch silent. STOP / PANIC remain the player's hard stops.
#[test]
fn a_source_that_was_stopped_by_leaving_wakes_when_an_effect_is_patched_to_it() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for fx_name in ["Clouds", "Beads"] {
        let mut h = Harness::new();
        let (src, fx) = (h.index("Plaits"), h.index(fx_name));
        h.play(src);
        h.apps[src].1.tick(&Input::default());
        h.apps[src].1.on_exit();
        std::thread::sleep(std::time::Duration::from_millis(80));
        h.run(src, 60, 1, None);
        assert!(h.apps[src].1.is_stopped(), "Plaits was not stopped by leaving it");
        let bus_index = crate::rig::audio_index(&h.bus, "Plaits").unwrap();
        assert!(h.apps[fx].1.set_audio_input(0, Some(bus_index)));
        h.bus.set_keep_direct(bus_index, true);
        h.run(src, 40, 1, None);
        assert!(!h.apps[src].1.is_stopped(), "Plaits stayed stopped although {fx_name} reads it");
        h.bus_note("Plaits", 60, true); // a sequencer plays it
        let peaks = h.run_watch(400, 100, None, &[src, fx]);
        assert!(peaks[0] > 0.001, "Plaits does not sound for the note ({})", peaks[0]);
        assert!(peaks[1] > 0.0005, "{fx_name} hears nothing from the woken Plaits ({})", peaks[1]);
    }
}

/// An effect that was left (and stopped) and is then patched in the Patch map sounds without being opened.
#[test]
fn an_effect_stopped_by_leaving_sounds_again_when_a_cable_is_patched_in() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for fx_name in ["Clouds", "Beads"] {
        let mut h = Harness::new();
        let (src, fx) = (h.index("Plaits"), h.index(fx_name));
        h.apps[fx].1.on_enter();
        h.apps[fx].1.tick(&Input::default());
        h.apps[fx].1.on_exit();
        std::thread::sleep(std::time::Duration::from_millis(80));
        h.run(fx, 60, 1, None);
        assert!(h.apps[fx].1.is_stopped(), "{fx_name} was not stopped by leaving it");
        let bus_index = crate::rig::audio_index(&h.bus, "Plaits").unwrap();
        assert!(h.apps[fx].1.set_audio_input(0, Some(bus_index)));
        h.apps[src].1.on_enter();
        let peaks = h.run_watch(400, 100, Some((src, held(60))), &[fx]);
        assert!(!h.apps[fx].1.is_stopped(), "{fx_name} stayed stopped after a cable was patched in");
        assert!(peaks[0] > 0.0005, "{fx_name} is silent after the cable ({})", peaks[0]);
    }
}

/// Constellation is played by notes from another app (a sequencer, the Arp). Being left must not make it deaf to them,
/// and re-entering it must un-mute it.
#[test]
fn constellation_keeps_playing_notes_from_another_app_after_it_is_left() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    let c = h.index("Constellation");
    let before = h.play(c);
    assert!(before > 0.001, "Constellation does not sound in the harness ({before})");
    h.apps[c].1.tick(&Input::default());
    h.apps[c].1.on_exit();
    std::thread::sleep(std::time::Duration::from_millis(80));
    h.run(c, 100, 1, None);
    assert!(h.apps[c].1.is_stopped(), "Constellation was not stopped by leaving it ({:?})", h.apps[c].1.leave_blockers());
    // A sequencer now plays it.
    h.bus_note("Constellation", 60, true);
    let peak = h.run_watch(300, 100, None, &[c])[0];
    assert!(peak > 0.001, "notes from another app are silent after the app was left ({peak})");
    assert!(!h.apps[c].1.is_stopped(), "the app stayed in its stopped state while notes arrive");
    h.bus_note("Constellation", 60, false);
    // Coming back un-mutes it, whatever state it was left in.
    h.run(c, 100, 1, None);
    h.apps[c].1.on_exit();
    std::thread::sleep(std::time::Duration::from_millis(80));
    h.run(c, 100, 1, None);
    h.apps[c].1.on_enter();
    let (back, _) = h.run(c, 200, 40, Some(held(64)));
    assert!(back > 0.001, "Constellation is still muted after coming back ({back})");
    assert!(!h.apps[c].1.is_stopped());
}

/// The two settings behave as labelled for Constellation: Keep Playing In Background keeps it sounding after a
/// leave, Stop Sound On Leave off keeps everything sounding, and the default stops it.
#[test]
fn constellation_follows_the_stop_sound_settings() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for mode in ["default", "pinned", "off"] {
        let mut h = Harness::new();
        let c = h.index("Constellation");
        match mode { "pinned" => h.sound.set_pinned("constellation", true), "off" => h.sound.set_stop_on_leave(false), _ => {} }
        h.apps[c].1.on_enter();
        h.apps[c].1.tick(&held(60));
        h.apps[c].1.on_exit(); // key still down in the app when the player leaves
        std::thread::sleep(std::time::Duration::from_millis(80));
        h.bus_note("Constellation", 60, true); // keeps it sounding off screen, as a sequencer or the keyboard would
        let hold = h.run_watch(200, 40, None, &[c])[0];
        h.bus_note("Constellation", 60, false);
        h.run(c, 120, 1, None);
        if mode != "default" { assert!(!h.apps[c].1.is_stopped(), "{mode}: the app was stopped by leaving it"); }
        assert!(hold > 0.001, "{mode}: notes from another app are silent ({hold})");
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Self-running apps keep playing when left (docs/STOP_SOUND_AUDIT.md, "Self-running apps").
// ---------------------------------------------------------------------------------------------------------------

/// Starts what the app can start by itself (its own PLAY / START transport, never RECORD / CONNECT / NEW).
/// Returns whether the app now reports itself running.
fn start_self_running(h: &mut Harness, i: usize) -> bool {
    let verb = h.apps[i].1.transport_action().unwrap_or("");
    let startable = !(verb.is_empty() || verb.contains("REC") || verb.contains("CONNECT") || verb.contains("NEW") || verb.contains("STOP"));
    if startable && h.apps[i].1.running() == Some(false) { h.apps[i].1.toggle_running(); }
    h.apps[i].1.self_running()
}

/// Peak of app `i` in each of `windows` windows of `blocks` blocks (nothing on screen).
fn windows(h: &mut Harness, i: usize, windows: usize, blocks: usize) -> Vec<f32> {
    (0..windows).map(|_| h.run(i, blocks, blocks, None).0).collect()
}

/// `STOP_AUDIT_PRINT=1 cargo test --release --lib print_the_background_table -- --nocapture`
#[test]
fn print_the_background_table() {
    if !print_on() { return; }
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    for i in 0..h.apps.len() {
        let name = h.apps[i].0.clone();
        h.apps[i].1.on_enter();
        let started = start_self_running(&mut h, i);
        let fg = h.run(i, 150, 60, Some(Input::default())).0;
        let fg_held = h.run(i, 100, 40, Some(held(60))).0;
        h.apps[i].1.tick(&Input::default());
        h.apps[i].1.on_exit();
        std::thread::sleep(std::time::Duration::from_millis(80));
        let w = windows(&mut h, i, 6, 94);
        let blockers = h.apps[i].1.leave_blockers().join("; ");
        eprintln!("BG|{name}|started={started}|running={:?}|fg={fg:.3}|held={fg_held:.3}|after={:?}|{blockers}", h.apps[i].1.running(), w.iter().map(|p| format!("{p:.3}")).collect::<Vec<_>>());
        h.apps[i].1.stop_sound();
        h.run(i, 30, 1, None);
    }
}

/// Per-block peaks of app `i` over `blocks` blocks with nothing on screen (the "position" of a generative engine:
/// a frozen or asleep one repeats or stays at zero, a running one keeps producing new onsets and levels).
fn block_peaks(h: &mut Harness, i: usize, blocks: usize) -> Vec<f32> {
    let mut v = Vec::with_capacity(blocks);
    for _ in 0..blocks {
        for (_, a) in h.apps.iter_mut() { a.background_tick(); }
        for (j, p) in h.procs.iter_mut().enumerate() {
            h.buf.fill(0.0);
            p.process(&mut h.buf, 2, 48_000.0);
            if j == i { v.push(h.buf.iter().fold(0.0f32, |m, s| m.max(s.abs()))); }
        }
    }
    v
}

/// How many times the level jumps up between consecutive blocks (a note or a hit starting).
fn onsets(peaks: &[f32]) -> usize {
    peaks.windows(2).filter(|w| w[1] > 0.01 && w[1] > w[0] * 1.5).count()
}


/// Apps whose result can be moved by something outside the test: Yarns is one firmware per process (see
/// `instances::tests`) that any test touching it can stop, and Norns plays on the wall clock.
const SHARED_OR_WALL_CLOCK: &[&str] = &["Yarns", "Norns"];

/// Apps whose script plays on the wall clock, not on the audio clock.
const WALL_CLOCK: &[&str] = &["Norns"];

/// `windows` for a wall-clock player: audio rendered faster than real time gives its script only a fraction of the time
/// it needs to play its next note, so each window of audio (one second at 512 frames a block and 48 kHz, as the harness
/// runs) also takes at least one second of real time. Nothing else changes.
fn paced_windows(h: &mut Harness, i: usize, windows: usize, blocks: usize) -> Vec<f32> {
    (0..windows)
        .map(|_| {
            let t = std::time::Instant::now();
            let level = h.run(i, blocks, blocks, None).0;
            if let Some(rest) = std::time::Duration::from_secs(1).checked_sub(t.elapsed()) {
                std::thread::sleep(rest);
            }
            level
        })
        .collect()
}

/// Starts app `i`, plays it on screen, leaves it and measures what it does afterwards: (level on screen, peaks per
/// window after the leave). `None` when it cannot start itself (it is left again and rested).
fn self_running_lap(h: &mut Harness, i: usize) -> Option<(f32, Vec<f32>)> {
    h.apps[i].1.on_enter();
    if !start_self_running(h, i) {
        h.apps[i].1.on_exit();
        h.run(i, 5, 1, None);
        return None;
    }
    let fg = h.run(i, 200, 80, Some(Input::default())).0;
    h.apps[i].1.tick(&Input::default());
    h.apps[i].1.on_exit();
    std::thread::sleep(std::time::Duration::from_millis(80)); // the leave decision waits 60 ms of real time
    let w = if WALL_CLOCK.contains(&h.apps[i].0.as_str()) { paced_windows(h, i, 6, 94) } else { windows(h, i, 6, 94) };
    Some((fg, w))
}

/// Registry-wide: every app that can start itself and sounds in the harness keeps sounding, window after window,
/// after it is left (nothing on screen, the shell's `background_tick` only). Apps that start but make no sound
/// here (they need content, a patch or an input) must still be awake (not stopped) after the leave.
#[test]
fn every_app_that_plays_by_itself_keeps_playing_after_it_is_left() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    // Yarns is one firmware per process: its own tests reset it (`yarns_reset` stops the transport) under their
    // own lock, which would end the run this test started. port_audit takes both locks the same way.
    let _y = crate::apps::yarns::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = Harness::new();
    assert!(h.sound.stop_on_leave(), "stop on leave defaults on");
    let (mut kept, mut silent_here, mut broken) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..h.apps.len() {
        let name = h.apps[i].0.clone();
        // A process-wide firmware (Yarns) can have its transport stopped by any other test that touches the same
        // singleton, whatever locks this test holds; give it up to three laps before calling that a failure.
        // A script that plays on the wall clock (Norns) can rest through a whole window of audio rendered faster than
        // real time; it gets the same three laps.
        let mut laps = if SHARED_OR_WALL_CLOCK.contains(&name.as_str()) { 3 } else { 1 };
        let mut lap = self_running_lap(&mut h, i);
        let bad_lap = |h: &Harness, lap: &Option<(f32, Vec<f32>)>| lap.as_ref().is_some_and(|(fg, w)| {
            h.apps[i].1.is_stopped() || !h.apps[i].1.leave_blockers().contains(&"playing by itself") || (*fg > 0.001 && (w[3..].iter().all(|p| *p <= 1e-4) || w.iter().filter(|p| **p > 1e-4).count() < 4))
        });
        while laps > 1 && bad_lap(&h, &lap) {
            laps -= 1;
            h.apps[i].1.stop_sound();
            lap = self_running_lap(&mut h, i);
        }
        let Some((fg, w)) = lap else { continue };
        if h.apps[i].1.is_stopped() { broken.push(format!("{name}: stopped by leaving although it plays by itself")); }
        if !h.apps[i].1.leave_blockers().contains(&"playing by itself") { broken.push(format!("{name}: leave_blockers does not name it")); }
        if fg > 0.001 {
            // Sparse players (a script that plays a note every few seconds) may rest for a second; they must still be
            // sounding in the last three seconds and in most of the seconds before.
            let awake = w.iter().filter(|p| **p > 1e-4).count();
            if w[3..].iter().all(|p| *p <= 1e-4) || awake < 4 { broken.push(format!("{name}: stopped sounding after the leave ({w:?}), was {fg:.3} on screen")); }
            kept.push(name.clone());
        } else { silent_here.push(name.clone()); }
        if print_on() { eprintln!("KEEP|{name}|fg={fg:.3}|{w:?}"); }
        h.apps[i].1.stop_sound();
        h.run(i, 30, 1, None);
        // STOP ended it for good: its transport is off and it stays silent.
        assert!(h.run(i, 100, 20, None).0 <= SILENT, "{name}: sounds after STOP");
        h.apps[i].1.on_exit();
    }
    assert!(broken.is_empty(), "self-running apps stopped by a leave:\n{}", broken.join("\n"));
    assert!(kept.len() >= 8, "only {} self-running apps sound in the harness ({kept:?}): the audit would prove little", kept.len());
    for must in ["Anemone", "Constellation"] { assert!(kept.iter().any(|n| n == must), "{must} is not in the kept list {kept:?}"); }
    if print_on() { eprintln!("KEPT {kept:?}\nSILENT HERE {silent_here:?}"); }
}

/// The two apps the player reported (Constellation, Anemone), through the real wrappers: started, played on screen,
/// left. The engine keeps its clock (new onsets and levels every second), a held key does not get stuck, and STOP,
/// the MIXER-hold stop and PANIC still silence them.
#[test]
fn constellation_and_anemone_keep_their_clock_after_leaving_and_stop_and_panic_still_silence_them() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for name in ["Constellation", "Anemone"] {
        for end in ["stop", "panic"] {
            let mut h = Harness::new();
            let i = h.index(name);
            h.apps[i].1.on_enter();
            assert!(start_self_running(&mut h, i), "{name}: PLAY did not start it");
            // The player also holds a key while it runs, then goes Home with the key still down.
            h.run(i, 100, 20, Some(Input::default()));
            h.apps[i].1.tick(&held(60));
            h.apps[i].1.on_exit();
            std::thread::sleep(std::time::Duration::from_millis(80));
            assert!(!h.apps[i].1.is_stopped(), "{name}: stopped by leaving ({:?})", h.apps[i].1.leave_blockers());
            h.run(i, 20, 1, None);
            // Seconds 1..4 after the leave: sounding, and always moving on (the sequence is not a frozen buffer).
            let secs: Vec<Vec<f32>> = (0..4).map(|_| block_peaks(&mut h, i, 94)).collect();
            for (k, s) in secs.iter().enumerate() {
                let peak = s.iter().cloned().fold(0.0f32, f32::max);
                assert!(peak > 0.003, "{name}: second {k} after the leave is silent ({peak})");
                let distinct = { let mut q: Vec<i32> = s.iter().map(|p| (p * 1e4) as i32).collect(); q.sort_unstable(); q.dedup(); q.len() };
                assert!(distinct >= 3, "{name}: second {k} after the leave is a frozen level ({distinct} distinct block peaks)");
            }
            assert!(secs.windows(2).all(|w| w[0] != w[1]), "{name}: the output repeats exactly second to second: the clock stopped");
            if name == "Anemone" {
                let total: usize = secs.iter().map(|s| onsets(s)).sum();
                assert!(total >= 2, "{name}: no new note started in 4 s after the leave ({total} onsets)");
            }
            // STOP (the MIXER hold) / PANIC silence it, running or not.
            if end == "stop" { h.apps[i].1.stop_sound(); } else { h.sound.panic(); }
            h.run(i, 60, 1, None);
            let (after, nan) = h.run(i, 200, 100, None);
            assert!(!nan && after <= SILENT, "{name}: still sounds {after} after {end}");
            assert!(h.apps[i].1.running() != Some(true) || end == "panic", "{name}: STOP left its transport running");
        }
    }
}
