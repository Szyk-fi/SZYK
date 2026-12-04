//! Foundry as a whole: pads, the pattern, the kits, the output's health, the real-time rules, the buses.

use super::model::*;
use super::slide::*;
use super::*;
use crate::app::play_kit::PlayHost;

const SR: f32 = 48_000.0;

fn proc_of(app: &mut FoundryApp) -> Box<dyn AudioProcessor> {
    app.audio_processor().expect("Foundry makes sound")
}

/// Renders `secs` in blocks of `block` frames (stereo), ticking the app once a block. Returns the left channel.
fn run(app: &mut FoundryApp, p: &mut Box<dyn AudioProcessor>, secs: f32, block: usize, input: &Input) -> Vec<f32> {
    let n = (secs * SR) as usize / block;
    let mut out = Vec::with_capacity(n * block);
    let mut buf = vec![0.0f32; block * 2];
    for _ in 0..n {
        app.tick(input);
        buf.fill(0.0);
        p.process(&mut buf, 2, SR);
        out.extend(buf.iter().step_by(2));
    }
    out
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |a, v| a.max(v.abs()))
}

fn pad(p: usize) -> Input {
    Input { grid: std::array::from_fn(|i| i == p), pad_velocity: std::array::from_fn(|i| if i == p { 0.9 } else { 0.0 }), ..Input::default() }
}

#[test]
fn a_struck_pad_sounds_and_then_goes_quiet() {
    for l in 0..NL {
        let mut app = FoundryApp::bare();
        let mut p = proc_of(&mut app);
        let quiet = run(&mut app, &mut p, 0.1, 512, &Input::default());
        assert_eq!(peak(&quiet), 0.0, "nothing plays before a pad is struck");
        let hit = run(&mut app, &mut p, 0.05, 512, &pad(l));
        let rest = run(&mut app, &mut p, 0.5, 512, &Input::default());
        let all: Vec<f32> = hit.iter().chain(rest.iter()).copied().collect();
        assert!(peak(&all) > 0.005, "lane {l} ({}): the pad makes sound, peak {}", SOURCES[app.m.lanes[l].src as usize], peak(&all));
        // every voice switches itself off within its cap; the reverb tail then dies away
        let _ = run(&mut app, &mut p, sources::MAX_S + 0.5, 512, &Input::default());
        let tail = run(&mut app, &mut p, 2.0, 512, &Input::default());
        assert!(peak(&tail) < 1e-3, "lane {l}: quiet again, peak {}", peak(&tail));
    }
}

#[test]
fn the_pattern_plays_while_the_transport_runs_and_stops_with_it() {
    let mut app = FoundryApp::bare();
    let mut p = proc_of(&mut app);
    app.clock.start();
    let out = run(&mut app, &mut p, 3.0, 512, &Input::default());
    assert!(peak(&out) > 0.02, "kit 0 plays, peak {}", peak(&out));
    let steps: Vec<u64> = (0..NL).map(|l| app.sh.pos[l].load(Relaxed)).collect();
    assert!(steps.iter().all(|s| *s != u64::MAX && *s > 10), "the lanes have walked: {steps:?}");
    app.clock.stop();
    let _ = run(&mut app, &mut p, sources::MAX_S + 3.0, 512, &Input::default());
    let tail = run(&mut app, &mut p, 1.0, 512, &Input::default());
    assert!(peak(&tail) < 1e-3, "stopped, it goes quiet: {}", peak(&tail));
}

/// Every kit, playing, with the conductor at its corners: finite, below 1, no DC.
#[test]
fn every_kit_is_finite_below_one_and_has_no_dc() {
    for k in 0..KITS.len() {
        for (d, c, t) in [(0.5, 0.2, 0.3), (1.0, 1.0, 1.0)] {
            let mut app = FoundryApp::bare();
            app.load_kit(k);
            app.m.density = d;
            app.m.chaos = c;
            app.m.tension = t;
            app.m.space = 1.0;
            app.m.reso_fb = 1.0;
            for l in app.m.lanes.iter_mut() {
                l.level = 1.0;
                l.reso = 1.0;
                l.send = 1.0;
            }
            app.publish();
            let mut p = proc_of(&mut app);
            app.clock.start();
            let out = run(&mut app, &mut p, 6.0, 512, &Input::default());
            assert!(out.iter().all(|x| x.is_finite()), "kit {k}");
            let pk = peak(&out);
            assert!(pk < 1.0 && pk > 0.01, "kit {} ({d},{c},{t}): peak {pk}", KITS[k]);
            let mean = out.iter().map(|x| *x as f64).sum::<f64>() / out.len() as f64;
            assert!(mean.abs() < 0.005, "kit {}: DC {mean}", KITS[k]);
        }
    }
}

#[test]
fn the_same_settings_play_the_same_samples() {
    let render = || {
        let mut app = FoundryApp::bare();
        app.load_kit(2);
        let mut p = proc_of(&mut app);
        app.clock.start();
        run(&mut app, &mut p, 3.0, 512, &Input::default())
    };
    assert_eq!(render(), render());
}

#[test]
fn the_block_size_does_not_change_the_sound() {
    let render = |block: usize| {
        let mut app = FoundryApp::bare();
        app.load_kit(0);
        // 5625/64 BPM is exactly 2^-15 beats a sample, so the shared clock's running beat is exact whatever the block
        // size; at 112 BPM its rounding alone can land a step one sample earlier or later, which is not Foundry's doing
        app.m.tempo = 5625.0 / 64.0;
        app.clock.set_bpm(app.m.tempo);
        app.publish();
        let mut p = proc_of(&mut app);
        app.clock.start();
        // the clock takes a start at the end of the block it was asked in, so one fixed block first puts the
        // downbeat on the first sample of every render below
        p.process(&mut [0.0f32; 128], 2, SR);
        let mut out = run(&mut app, &mut p, 3.0, block, &Input::default());
        out.truncate((2.9 * SR) as usize);
        out
    };
    let (a, b, c) = (render(64), render(512), render(300));
    let diff = |x: &[f32], y: &[f32]| x.iter().zip(y).fold(0.0f32, |m, (p, q)| m.max((p - q).abs()));
    let first = a.iter().zip(&b).position(|(p, q)| (p - q).abs() > 1e-4);
    assert!(diff(&a, &b) < 1e-4, "64 vs 512: {} first at {first:?}", diff(&a, &b));
    assert!(diff(&b, &c) < 1e-4, "512 vs 300: {}", diff(&b, &c));
}

#[test]
fn the_audio_thread_allocates_nothing() {
    use crate::apps::studio::tests::alloc_guard;
    for k in [0usize, 2, 7, 8] {
        let mut app = FoundryApp::bare();
        app.load_kit(k);
        app.m.density = 0.9;
        app.m.tension = 0.9;
        app.publish();
        let mut p = proc_of(&mut app);
        app.clock.start();
        let mut buf = vec![0.0f32; 1024];
        for _ in 0..5 {
            p.process(&mut buf, 2, SR);
        }
        let mut n = 0;
        for i in 0..300 {
            if i % 16 == 0 {
                app.tick(&pad(i / 16 % 8));
                app.tick(&Input::default());
            }
            n += alloc_guard::count(|| p.process(&mut buf, 2, SR)).1;
        }
        assert_eq!(n, 0, "kit {}: {n} allocator calls in 300 blocks", KITS[k]);
    }
}

/// The cost of a 512-frame block at 48 kHz (10,667 us of real time), the busiest kits with everything turned up.
#[test]
fn cpu_cost_per_block() {
    let (mut mean_all, mut p99_all) = (0.0f64, 0.0f64);
    for k in 0..KITS.len() {
        let mut app = FoundryApp::bare();
        app.load_kit(k);
        app.m.density = 1.0;
        app.m.tension = 1.0;
        for l in app.m.lanes.iter_mut() {
            l.rate = l.rate.max(0.8);
        }
        app.publish();
        let mut p = proc_of(&mut app);
        app.clock.start();
        let mut buf = vec![0.0f32; 1024];
        let mut times = Vec::with_capacity(800);
        for i in 0..800 {
            buf.fill(0.0);
            let t = std::time::Instant::now();
            p.process(&mut buf, 2, SR);
            if i >= 20 {
                times.push(t.elapsed().as_secs_f64() * 1e6);
            }
        }
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        times.sort_by(|a, b| a.total_cmp(b));
        let p99 = times[times.len() * 99 / 100];
        let worst = times[times.len() - 1];
        eprintln!("FOUNDRY CPU kit {:<12} mean {mean:7.1} us, p99 {p99:7.1} us, worst {worst:7.1} us per 512 frames (budget 10667)", KITS[k]);
        mean_all = mean_all.max(mean);
        p99_all = p99_all.max(p99);
    }
    // The single worst block is left out of the assertion: on a shared test machine it measures the scheduler
    // (another build preempting this thread), not Foundry. The mean and the 99th percentile are what it costs.
    assert!(mean_all < 10_667.0 * 0.25, "mean block {mean_all} us");
    assert!(p99_all < 10_667.0, "99th percentile block {p99_all} us");
}

#[test]
fn recording_writes_struck_pads_into_the_steps() {
    let mut app = FoundryApp::bare();
    let mut p = proc_of(&mut app);
    app.rec = true;
    app.m.lanes[2].rec = 0;
    app.clock.start();
    let _ = run(&mut app, &mut p, 0.5, 512, &Input::default());
    let _ = run(&mut app, &mut p, 0.02, 512, &pad(2));
    let _ = run(&mut app, &mut p, 0.1, 512, &Input::default());
    assert_eq!(app.m.lanes[2].rec.count_ones(), 1, "one strike, one step written");
    app.sel = 2;
    app.kit_edit(CLEAR, 1);
    assert_eq!(app.m.lanes[2].rec, 0);
}

#[test]
fn pads_mute_solo_and_scenes() {
    let mut app = FoundryApp::bare();
    // PLAY layer: pads 9-16 mute
    app.tick(&pad(10));
    app.tick(&Input::default());
    assert!(app.m.lanes[2].mute);
    app.toggle_grid_mode();
    app.tick(&pad(11));
    app.tick(&Input::default());
    assert!(app.m.lanes[3].solo);
    // SCENES layer: hold stores, a tap recalls
    app.toggle_grid_mode();
    let saved = app.m;
    for _ in 0..HOLD_FRAMES + 2 {
        app.tick(&pad(4));
    }
    app.tick(&Input::default());
    assert_eq!(app.scenes[4], Some(saved));
    app.load_kit(5);
    assert_ne!(app.m, saved);
    app.tick(&pad(4));
    app.tick(&Input::default());
    assert_eq!(app.m, saved, "a tap brings the scene back");
    // mutate, copy, edit side
    let before = app.m.lanes[app.sel].a;
    app.tick(&pad(8));
    app.tick(&Input::default());
    assert_ne!(app.m.lanes[app.sel].a, before);
    app.tick(&pad(10));
    app.tick(&Input::default());
    assert!(app.m.lanes.iter().all(|l| l.a == l.b));
}

#[test]
fn a_held_pad_rolls() {
    let mut app = FoundryApp::bare();
    let mut p = proc_of(&mut app);
    let mut held = pad(0);
    held.pad_pressure[0] = 1.0;
    let before = app.sh.flash[0].load(Relaxed);
    let _ = run(&mut app, &mut p, 1.0, 512, &held);
    let n = app.sh.flash[0].load(Relaxed) - before;
    assert!(n >= 6, "a firm hold rolls the lane: {n} strikes in a second");
}

#[test]
fn notes_play_the_lanes_and_hits_go_out_as_notes() {
    use crate::clock::Clock;
    let notes = Arc::new(NoteBus::new());
    let sink = notes.register_instrument("sink", "Sink").unwrap();
    let mut app = FoundryApp::new(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), Some(Arc::clone(&notes)));
    let mut p = proc_of(&mut app);
    let slot = notes.instrument_index(NAME).expect("Foundry takes notes");
    notes.inbox(slot).unwrap().note_on(36, 120);
    let out = run(&mut app, &mut p, 0.2, 512, &Input::default());
    assert!(peak(&out) > 0.005, "note 36 strikes lane 1");
    assert!(app.hits.set_by_label("Sink"), "the hits can be routed");
    let before = sink.strike_total();
    app.clock.start();
    let _ = run(&mut app, &mut p, 2.0, 512, &Input::default());
    assert!(sink.strike_total() > before, "the pattern's strikes arrive as notes");
}

#[test]
fn a_kit_chip_and_the_kit_control_load_kits() {
    let mut app = slide_test_app();
    app.kit_set_norm(KIT, 1.0);
    assert_eq!(app.kit, KITS.len() - 1);
    assert_eq!(app.m, kit(KITS.len() - 1));
    app.kit_set_norm(KIT, 3.0 / 9.0);
    assert_eq!(app.kit_value(KIT), "TEMPLE");
}

#[test]
fn transport_follows_the_device_clock_when_asked() {
    use crate::clock::Clock;
    let dev = Arc::new(Clock::new());
    let mut app = FoundryApp::new(Arc::clone(&dev), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None);
    app.kit_set_norm(TRANSPORT, 1.0);
    assert!(app.clock.follows());
    dev.set_bpm(133.0);
    assert_eq!(app.kit_value(TEMPO), "133 FOLLOW");
}

#[test]
fn a_trigger_input_strikes_its_lane_and_the_gate_output_answers() {
    use crate::clock::Clock;
    use crate::util::AtomicF32;
    let modbus = Arc::new(ModBus::new());
    let trig: [Arc<AtomicF32>; NL] = std::array::from_fn(|_| Arc::new(AtomicF32::new(0.0)));
    let voct = Arc::new(AtomicF32::new(0.0));
    let gate = std::array::from_fn(|l| modbus.declare_source(ID, &format!("{NAME}: Lane {} Gate", l + 1)).unwrap());
    let vel = modbus.declare_source(ID, &format!("{NAME}: Velocity")).unwrap();
    let w = engine::Wiring {
        trig_in: std::array::from_fn(|l| Some(Arc::clone(&trig[l]))),
        voct: Some(Arc::clone(&voct)),
        outs: Some(engine::Outs { modbus: Arc::clone(&modbus), gate, vel }),
        ..engine::Wiring::default()
    };
    let (hits, _) = NoteRoute::new(None, HITS_NAME, ID, false);
    let mut app = FoundryApp::build(Arc::new(Transport::new(Arc::new(Clock::new()))), Some(w), hits);
    let mut p = proc_of(&mut app);
    let quiet = run(&mut app, &mut p, 0.05, 512, &Input::default());
    assert_eq!(peak(&quiet), 0.0);
    trig[3].set(0.9);
    let hit = run(&mut app, &mut p, 0.011, 512, &Input::default());
    assert!(modbus.peek_source(gate[3]) > 0.5, "lane 4's gate is high after its trigger");
    assert!(modbus.peek_source(gate[2]) < 0.5, "lane 3's is not");
    assert!((modbus.peek_source(vel) - 0.9).abs() < 1e-6, "the velocity output holds the strike's height");
    let rest = run(&mut app, &mut p, 0.3, 512, &Input::default());
    assert!(peak(&hit).max(peak(&rest)) > 0.005, "the trigger struck lane 4");
    assert!(modbus.peek_source(gate[3]) < 0.5, "the gate falls again");
    // held high, it does not strike again; it re-arms only after falling through 0.25
    let n0 = app.sh.flash[3].load(std::sync::atomic::Ordering::Relaxed);
    let _ = run(&mut app, &mut p, 0.1, 512, &Input::default());
    assert_eq!(app.sh.flash[3].load(std::sync::atomic::Ordering::Relaxed), n0);
    trig[3].set(0.0);
    let _ = run(&mut app, &mut p, 0.02, 512, &Input::default());
    trig[3].set(1.0);
    let _ = run(&mut app, &mut p, 0.02, 512, &Input::default());
    assert_ne!(app.sh.flash[3].load(std::sync::atomic::Ordering::Relaxed), n0, "a second rise strikes again");
}
