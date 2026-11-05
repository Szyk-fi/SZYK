//! The device transport as the owner meets it: several apps on ONE shared clock. Pressing play in a master
//! (Loom, Studio) starts the shared clock; the pattern players that are `Own` (the default) must not be dragged
//! along, the ones set to `Follow` must start in time, and an Own app that is started must not start or stop
//! the shared clock. See the header of `clock.rs` for the rules.
#![cfg(test)]

use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::NoteBus;
use crate::util::AtomicF32;
use std::sync::Arc;

const SR: f32 = 48_000.0;
const BLOCK: usize = 480;

fn temp(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("portamax-transport-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Player {
    name: &'static str,
    app: Box<dyn App>,
    proc: Box<dyn AudioProcessor>,
    heard: f32,
}

struct World {
    clock: Arc<Clock>,
    loom: Box<dyn App>,
    loom_proc: Box<dyn AudioProcessor>,
    studio: Box<dyn App>,
    studio_proc: Box<dyn AudioProcessor>,
    own: Vec<Player>,
    follow: Vec<Player>,
}

fn player(name: &'static str, mut app: Box<dyn App>) -> Player {
    let proc = app.audio_processor().expect("an audio processor");
    Player { name, app, proc, heard: 0.0 }
}

impl World {
    fn new() -> World {
        let clock = Arc::new(Clock::new());
        clock.set_bpm(120.0);
        let (modbus, bus, mixer) = (Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
        let sens = || Arc::new(AtomicF32::new(0.1));
        let nav = || Arc::new(AtomicF32::new(3.0));
        let mut loom: Box<dyn App> = Box::new(crate::apps::loom::LoomApp::new(Arc::clone(&clock), None, Arc::clone(&modbus), Arc::clone(&bus), Arc::clone(&mixer)));
        let loom_proc = loom.audio_processor().unwrap();
        let mut studio: Box<dyn App> = Box::new(crate::apps::studio::StudioApp::new(Arc::clone(&clock), Arc::new(NoteBus::new()), Arc::clone(&modbus), Arc::clone(&bus), Arc::clone(&mixer), Arc::new(crate::studio_link::StudioLink::new())));
        let studio_proc = studio.audio_processor().unwrap();
        let orca_dir = temp("orca");
        std::fs::write(orca_dir.join("p.orca"), ".8D1\n...:05A.4\n").unwrap();
        // The Own players, as the registry builds them (Own is the default), on this shared clock.
        let own = vec![
            player("Furrow", Box::new(crate::apps::ledger::LedgerApp::new(sens(), nav(), Arc::clone(&modbus), Arc::clone(&bus), Arc::clone(&mixer)).on_device(Arc::clone(&clock)))),
            player("Sedge", Box::new(crate::apps::kria::KriaApp::with(&temp("kria"), Arc::new(crate::apps::kria::Link::new()), sens(), nav(), Arc::clone(&modbus), Arc::clone(&bus), Arc::clone(&mixer)).on_device(Arc::clone(&clock)))),
            player("Lichen", Box::new(crate::apps::orca::OrcaApp::with_dir(&orca_dir, sens(), nav(), Arc::clone(&modbus), Arc::clone(&bus), Arc::clone(&mixer)).on_device(Arc::clone(&clock)))),
            player("Skins", Box::new(crate::apps::skins::Skins::new(crate::apps::kids_kit::Sound::detached_with_clock(Arc::clone(&clock)), None))),
            player("Analog Drums", Box::new(crate::apps::analog_drums::DrumApp::new(Arc::clone(&clock), Arc::clone(&modbus), Arc::clone(&bus), Arc::clone(&mixer), None))),
        ];
        // The same kinds of app switched to Follow.
        let ledger_f = crate::apps::ledger::LedgerApp::new(sens(), nav(), Arc::clone(&modbus), Arc::clone(&bus), Arc::clone(&mixer)).following(Arc::clone(&clock));
        let orca_f = crate::apps::orca::OrcaApp::with_dir(&orca_dir, sens(), nav(), Arc::clone(&modbus), Arc::clone(&bus), Arc::clone(&mixer)).following(Arc::clone(&clock));
        let follow = vec![player("Furrow (Follow)", Box::new(ledger_f)), player("Lichen (Follow)", Box::new(orca_f))];
        World { clock, loom, loom_proc, studio, studio_proc, own, follow }
    }

    fn run(&mut self, seconds: f32) {
        let blocks = (seconds * SR / BLOCK as f32) as usize;
        let mut buf = vec![0.0f32; BLOCK * 2];
        for _ in 0..blocks {
            for p in [&mut self.loom_proc, &mut self.studio_proc] {
                buf.fill(0.0);
                p.process(&mut buf, 2, SR);
            }
            for pl in self.own.iter_mut().chain(self.follow.iter_mut()) {
                buf.fill(0.0);
                pl.proc.process(&mut buf, 2, SR);
                pl.heard += buf.iter().map(|v| v * v).sum::<f32>();
                pl.app.tick(&Input::default());
            }
            self.clock.end_block(BLOCK, SR);
        }
    }

    fn reset_heard(&mut self) {
        for p in self.own.iter_mut().chain(self.follow.iter_mut()) {
            p.heard = 0.0;
        }
    }
}

/// Loom and Studio are the masters: their play starts the shared clock, and the Own pattern players
/// (Ledger, Kria, Orca, Skins, Analog Drums) are not dragged along, while the Follow ones start in time.
#[test]
fn pressing_play_in_loom_or_studio_starts_the_clock_but_not_the_own_apps() {
    for master in ["loom", "studio"] {
        let mut w = World::new();
        w.run(0.2);
        w.reset_heard();
        // the master's play button
        if master == "loom" {
            w.loom.toggle_running();
        } else {
            w.studio.toggle_running();
        }
        w.run(3.0);
        assert!(w.clock.running(), "{master}: its play starts the shared clock");
        for p in &w.own {
            assert_eq!(p.app.running(), Some(false), "{master}: {} must not follow the shared transport by default", p.name);
            assert!(p.heard < 1e-9, "{master}: {} made sound ({}) without being started", p.name, p.heard);
        }
        for p in &w.follow {
            assert_eq!(p.app.running(), Some(true), "{master}: {} (Follow) joins the transport", p.name);
        }
        let ledger_follow = &w.follow[0];
        assert!(ledger_follow.heard > 1e-6, "{master}: a Follow Furrow plays in time ({})", ledger_follow.heard);
        // stopping the master leaves the Own apps exactly as they were (stopped)
        if master == "loom" {
            w.loom.toggle_running();
        } else {
            w.studio.toggle_running();
        }
        w.run(0.5);
        assert!(!w.clock.running());
        assert!(w.own.iter().all(|p| p.app.running() == Some(false)));
    }
}

/// An Own app runs by itself, on its own tempo, with the shared clock stopped or running, and neither starting
/// nor stopping it changes the shared clock.
#[test]
fn an_own_app_runs_by_itself_and_never_starts_or_stops_the_shared_clock() {
    let mut w = World::new();
    w.run(0.2);
    for i in 0..w.own.len() {
        w.run(2.0); // let any tail of the previous app die away
        w.reset_heard();
        w.own[i].app.toggle_running();
        w.run(3.0);
        let p = &w.own[i];
        assert_eq!(p.app.running(), Some(true), "{} is running after its own play", p.name);
        assert!(p.heard > 1e-6, "{} plays when started in the app ({})", p.name, p.heard);
        assert!(!w.clock.running(), "{}: starting it did not start the shared clock", w.own[i].name);
        // the others stayed quiet, and none of them is running
        assert!(w.own.iter().enumerate().all(|(j, q)| j == i || q.app.running() == Some(false)));
        for (j, q) in w.own.iter().enumerate() {
            if j > i {
                // (apps started earlier in this test may still ring out their release)
                assert!(q.heard < 1e-9, "{} started when {} did (heard {}, running {:?})", q.name, w.own[i].name, q.heard, q.app.running());
            }
        }
        // the shared clock starting and stopping does not touch it
        w.loom.toggle_running();
        w.run(0.5);
        w.loom.toggle_running();
        w.run(0.5);
        assert_eq!(w.own[i].app.running(), Some(true), "{} ignores the shared transport", w.own[i].name);
        // and stopping it does not touch the shared clock either
        w.loom.toggle_running();
        w.run(0.3);
        assert!(w.clock.running());
        w.own[i].app.toggle_running();
        w.run(0.3);
        assert!(w.clock.running(), "{}: stopping it did not stop the shared clock", w.own[i].name);
        assert_eq!(w.own[i].app.running(), Some(false));
        w.loom.toggle_running();
        w.run(0.3);
    }
}

/// A Follow app's own play button is the shared transport's (it is a Follow app by the owner's choice).
#[test]
fn a_follow_apps_play_button_is_the_shared_transport() {
    let mut w = World::new();
    w.run(0.2);
    w.follow[0].app.toggle_running();
    w.run(1.0);
    assert!(w.clock.running());
    assert_eq!(w.follow[1].app.running(), Some(true), "another Follow app plays with it");
    assert!(w.own.iter().all(|p| p.app.running() == Some(false)), "and the Own ones still do not");
    w.follow[0].app.toggle_running();
    w.run(0.5);
    assert!(!w.clock.running());
}
