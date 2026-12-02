//! Monsoon: the engine, the weather, the thunder and the groove, and the app around them.

use super::*;
use super::super::szyk_kit::Controls;

    fn new_app() -> MonsoonApp {
        MonsoonApp::seeded(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 12345).without_slide()
    }

    /// An engine with the weather stopped at `weather` (0..1), settled.
    fn still(weather: f32) -> engine::Monsoon {
        let mut e = engine::Monsoon::new(48_000.0, 99);
        e.set(45.0, 0.0, 1.0, 0.6, 120.0);
        // With the cycles stopped the rain is the cycles' present value plus the bias: find the bias that gives `weather`.
        let (mut lo, mut hi) = (-1.0f32, 1.0f32);
        for _ in 0..30 {
            let mid = (lo + hi) * 0.5;
            e.set_controls(&Controls { joy_x: mid, ..Default::default() });
            for _ in 0..40 {
                e.weather_step(1.0);
            }
            if e.rain() < weather { lo = mid } else { hi = mid }
        }
        e
    }

    fn seconds(e: &mut engine::Monsoon, s: f32, channels: usize) -> Vec<f32> {
        let mut all = Vec::new();
        let mut b = vec![0.0f32; 512 * channels];
        for _ in 0..(s * 48_000.0 / 512.0) as usize {
            e.render(&mut b, channels);
            all.extend_from_slice(&b);
        }
        all
    }

    fn rms(b: &[f32]) -> f32 {
        (b.iter().map(|s| s * s).sum::<f32>() / b.len() as f32).sqrt()
    }

    #[test]
    fn a_mist_is_a_few_drops_a_second_and_a_storm_is_dozens() {
        let (mut mist, mut storm) = (still(0.05), still(0.97));
        let (d0, d1) = (mist.drops, storm.drops);
        seconds(&mut mist, 10.0, 1);
        seconds(&mut storm, 10.0, 1);
        let (m, s) = ((mist.drops - d0) as f32 / 10.0, (storm.drops - d1) as f32 / 10.0);
        assert!((0.4..3.0).contains(&m), "mist: {m} drops a second");
        assert!((35.0..110.0).contains(&s), "storm: {s} drops a second");
    }

    #[test]
    fn a_storm_is_bigger_not_louder_and_stays_in_range() {
        let (mut rain, mut storm) = (still(0.5), still(1.0));
        let (a, b) = (seconds(&mut rain, 8.0, 2), seconds(&mut storm, 8.0, 2));
        assert!(b.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        let ratio = rms(&b) / rms(&a);
        assert!((0.8..2.6).contains(&ratio), "storm against steady rain, by level: {ratio}");
        assert!(rms(&b) < 0.3, "and it leaves headroom: {}", rms(&b));
    }

    #[test]
    fn the_storm_is_drops_not_hiss() {
        // The same storm with no drops falling (the same engine, the drop voices emptied every block) is what the wind
        // and the room leave: it must be a small part of the whole.
        let mut storm = still(1.0);
        let whole = rms(&seconds(&mut storm, 6.0, 1));
        let mut bare = still(1.0);
        let mut air = Vec::new();
        let mut b = vec![0.0f32; 64];
        for _ in 0..(6.0 * 48_000.0 / 64.0) as usize {
            bare.silence_drops();
            bare.render(&mut b, 1);
            air.extend_from_slice(&b);
        }
        assert!(rms(&air) < whole * 0.4, "wind alone {} against the whole {whole}", rms(&air));
    }

    #[test]
    fn a_bucket_drips_on_the_beat() {
        // Pad 5 (second row, second column): a drip every half beat. At 120 that is four a second.
        let mut e = still(0.0);
        e.set_controls(&Controls { joy_x: -1.0, pads: std::array::from_fn(|i| if i == 5 { 1.0 } else { 0.0 }), ..Default::default() });
        let before = e.drips;
        seconds(&mut e, 10.0, 1);
        let drips = e.drips - before;
        assert!((39..=42).contains(&drips), "{drips} drips in ten seconds");
        // At half the tempo, half as many.
        e.set(45.0, 0.0, 1.0, 0.6, 60.0);
        let before = e.drips;
        seconds(&mut e, 10.0, 1);
        assert!((19..=22).contains(&(e.drips - before)), "{} at 60", e.drips - before);
    }

    #[test]
    fn lightning_moves_the_chord_and_thunder_follows() {
        let mut e = still(0.5);
        let chord = e.chord();
        let quiet = seconds(&mut e, 3.0, 1);
        e.set_controls(&Controls { joy_x: 0.0, r1: true, ..Default::default() });
        let mut b = vec![0.0f32; 512];
        e.render(&mut b, 1);
        assert!(e.chord() != chord && e.flash() > 0.5, "a strike: a new chord and a flash");
        e.set_controls(&Controls { joy_x: 0.0, ..Default::default() });
        let after = seconds(&mut e, 4.0, 1);
        // Energy under 100 Hz: a slow average of the signal.
        let low = |x: &[f32]| {
            let mut y = 0.0f32;
            (x.iter().map(|s| { y += (s - y) * 0.01; y * y }).sum::<f32>() / x.len() as f32).sqrt()
        };
        assert!(low(&after) > low(&quiet) * 3.0, "thunder: the low end rises ({} from {})", low(&after), low(&quiet));
    }

    #[test]
    fn the_weather_moves_by_itself_stops_when_held_and_never_runs_the_same_way_twice() {
        let run = |seed: u32, hold: bool| {
            let mut e = engine::Monsoon::new(48_000.0, seed);
            e.set(45.0, 1.0, 0.7, 0.6, 120.0);
            e.set_controls(&Controls { joy_x: 0.0, l1: hold, ..Default::default() });
            (0..600).map(|_| { e.weather_step(1.0); e.rain() }).collect::<Vec<f32>>()
        };
        let a = run(1, false);
        let range = a.iter().cloned().fold(0.0, f32::max) - a.iter().cloned().fold(1.0, f32::min);
        assert!(range > 0.4, "ten minutes at full Change cover a wide range of weather: {range}");
        let b = run(2, false);
        assert!(a.iter().zip(&b).any(|(x, y)| (x - y).abs() > 0.2), "another start, another day");
        let held = run(1, true);
        assert!(held.iter().all(|v| (v - held[599]).abs() < 0.05) , "L1 holds it");
    }

    #[test]
    fn it_is_stereo_takes_any_rate_and_survives_a_storm_of_controls() {
        let mut e = still(0.8);
        e.set_controls(&Controls { joy_x: 1.0, joy_y: -1.0, ..Default::default() });
        let b = seconds(&mut e, 6.0, 2);
        let (l, r) = (rms(&b.iter().step_by(2).cloned().collect::<Vec<_>>()), rms(&b.iter().skip(1).step_by(2).cloned().collect::<Vec<_>>()));
        assert!(l > r * 1.15, "wind from the right pushes the rain left: {l} {r}");

        let mut seed = 21u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 512];
        for i in 0..1500 {
            if i % 300 == 0 {
                e.set_rate([22_050.0, 44_100.0, 96_000.0, 192_000.0, 48_000.0][i / 300]);
            }
            let mut c = Controls::default();
            for p in c.pads.iter_mut() {
                *p = if next() > 0.5 { next() } else { 0.0 };
            }
            c.joy_x = next() * 2.0 - 1.0;
            c.joy_y = next() * 2.0 - 1.0;
            c.l1 = next() > 0.8;
            c.r1 = next() > 0.9;
            e.set(next() * 127.0, next(), next(), next(), 20.0 + next() * 400.0);
            e.set_controls(&c);
            e.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
    }

    #[test]
    fn it_is_silent_when_opened_start_makes_it_rain_and_a_note_is_a_drop() {
        let mut app = new_app();
        app.host.params.set(P_WEATHER, 100.0);
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 1024];
        let mut peak = |app: &mut MonsoonApp, input: &Input, blocks: usize| {
            let mut m = 0.0f32;
            for _ in 0..blocks {
                app.tick(input);
                p.process(&mut b, 2, 48_000.0);
                m = m.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
            }
            m
        };
        assert_eq!(peak(&mut app, &Input::default(), 200), 0.0, "opened: nothing sounds by itself");
        let mut keys = crate::app::MidiKeys::default();
        keys.0[72] = 100;
        assert!(peak(&mut app, &Input { midi_keys: keys, ..Default::default() }, 4) > 0.05, "a routed note is a drop");
        app.toggle_running();
        assert!(peak(&mut app, &Input::default(), 200) > 0.05, "START: it rains");
        app.toggle_running();
        peak(&mut app, &Input::default(), 600);
        assert!(peak(&mut app, &Input::default(), 50) < 0.002, "stopped: it dies away");
    }

    #[test]
    fn the_app_plays_and_the_menu_and_panel_work() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 1024];
        app.tick(&Input { grid: std::array::from_fn(|i| i == 9), ..Default::default() });
        let mut loudest = 0.0f32;
        for _ in 0..100 {
            p.process(&mut b, 2, 48_000.0);
            loudest = loudest.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
        }
        assert!(loudest > 0.05, "a bucket alone is heard: {loudest}");
        assert_eq!(app.running(), Some(false));
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (9, 4, 4));
        assert!(x.kicker.contains("CHORD A") && !x.status.is_empty(), "the header names the chord and the weather: {} / {}", x.kicker, x.status);
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.host.menu && matches!(app.slint_extra(), SlintExtra::None));
        assert_eq!(app.slint_rows().len(), 12);
    }

// ---------------------------------------------------------------------------------------------------------------
// The thunder family, the groove and the tunings.
// ---------------------------------------------------------------------------------------------------------------

/// The size of the DFT of `x` at `hz`.
fn tone_at(x: &[f32], hz: f32) -> f32 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        let a = std::f64::consts::TAU * hz as f64 * i as f64 / 48_000.0;
        re += *v as f64 * a.cos();
        im += *v as f64 * a.sin();
    }
    ((re * re + im * im).sqrt() / x.len() as f64) as f32
}

fn mono_of(b: &[f32]) -> Vec<f32> {
    b.chunks(2).map(|f| f[0]).collect()
}

#[test]
fn a_played_clap_of_thunder_is_tuned_to_its_note_and_flashes() {
    // A routed note below C2 is thunder at that pitch: the roll folds it into 34..46, so note 30 sounds at 42 (92.5 Hz) and
    // note 33 at 45 (110 Hz). The pitch the DFT finds strongest in each is the note's own.
    let mut found = Vec::new();
    for note in [30.0f32, 33.0] {
        let mut e = still(0.0);
        e.set_kit(0, 0, 0, 0.0, 2, 1.0);
        let before = e.booms_started;
        e.play(note, 1.0);
        assert_eq!(e.booms_started, before + 1, "one clap");
        assert!(e.flash() > 0.9, "and it flashes");
        let x = mono_of(&seconds(&mut e, 4.0, 2));
        let (a, b) = (tone_at(&x[24_000..], 92.5), tone_at(&x[24_000..], 110.0));
        found.push((a, b));
    }
    assert!(found[0].0 > found[0].1 * 1.5, "note 30 sits at 92.5 Hz, not 110: {:?}", found[0]);
    assert!(found[1].1 > found[1].0 * 1.5, "note 33 sits at 110 Hz, not 92.5: {:?}", found[1]);
}

#[test]
fn the_strikes_thunder_follows_the_chord_it_moved_to() {
    // Pentatonic tuning, Roll: the root of the chord after the strike (the offset is 0 in this set) is the key's note, so the
    // roll is tuned to the root, folded into 34..46: root 45 gives 45 (110 Hz).
    let mut e = still(0.5);
    e.set_kit(2, 0, 0, 0.0, 2, 1.0);
    e.set_controls(&Controls { joy_x: 0.0, r1: true, ..Default::default() });
    let mut b = vec![0.0f32; 512];
    e.render(&mut b, 1);
    e.set_controls(&Controls { joy_x: 0.0, ..Default::default() });
    let x = seconds(&mut e, 6.0, 1);
    let (on, off) = (tone_at(&x[48_000..], 110.0), tone_at(&x[48_000..], 123.5));
    assert!(on > off * 1.5, "the roll sits on the root: {on} against a neighbour {off}");
}

#[test]
fn each_thunder_setting_arrives_in_its_own_time_and_off_is_silent() {
    // (setting, the earliest and the latest the thunder may come after the strike, seconds)
    for (kind, lo, hi) in [(1usize, 1.4f32, 4.1f32), (2, 0.3, 2.3), (3, 0.4, 2.1), (4, 0.0, 0.4), (5, 0.0, 0.3)] {
        for seed in 1..6u32 {
            let mut e = engine::Monsoon::new(48_000.0, seed);
            e.set(45.0, 0.0, 1.0, 0.6, 120.0);
            e.set_kit(0, 0, 0, 0.0, kind, 1.0);
            e.set_controls(&Controls { joy_x: -1.0, r1: true, ..Default::default() });
            let mut b = vec![0.0f32; 256];
            e.render(&mut b, 1);
            e.set_controls(&Controls { joy_x: -1.0, ..Default::default() });
            let (mut t, started) = (0.0f32, e.booms_started);
            while e.booms_started == started && t < 6.0 {
                e.render(&mut b, 1);
                t += 256.0 / 48_000.0;
            }
            assert!(t >= lo - 0.02 && t <= hi + 0.02, "setting {kind}, seed {seed}: thunder after {t} s, expected {lo}..{hi}");
        }
    }
    let mut e = still(0.5);
    e.set_kit(0, 0, 0, 0.0, 0, 1.0);
    e.set_controls(&Controls { joy_x: 0.0, r1: true, ..Default::default() });
    let started = e.booms_started;
    seconds(&mut e, 8.0, 1);
    assert!(e.flash() >= 0.0 && e.booms_started == started, "Off: lightning moves the chord but there is no thunder");
}

#[test]
fn thunder_on_the_beat_lands_on_the_beat() {
    // 120 bpm: a beat is 0.5 s. The strike waits for a beat, and the thunder comes a whole 2 or 4 beats after it.
    for seed in 1..6u32 {
        let mut e = engine::Monsoon::new(48_000.0, seed);
        e.set(45.0, 0.0, 1.0, 0.6, 120.0);
        e.set_kit(0, 0, 0, 0.0, 6, 1.0);
        e.set_controls(&Controls { joy_x: -1.0, ..Default::default() });
        let mut b = vec![0.0f32; 64];
        let mut t = 0.0f64;
        for _ in 0..(0.73 * 48_000.0 / 64.0) as usize {
            e.render(&mut b, 1);
            t += 64.0 / 48_000.0;
        }
        e.set_controls(&Controls { joy_x: -1.0, r1: true, ..Default::default() });
        e.render(&mut b, 1);
        t += 64.0 / 48_000.0;
        e.set_controls(&Controls { joy_x: -1.0, ..Default::default() });
        let (mut flash_at, mut boom_at) = (None, None);
        let started = e.booms_started;
        for _ in 0..(8.0 * 48_000.0 / 64.0) as usize {
            e.render(&mut b, 1);
            t += 64.0 / 48_000.0;
            if flash_at.is_none() && e.flash() > 0.9 {
                flash_at = Some(t);
            }
            if boom_at.is_none() && e.booms_started > started {
                boom_at = Some(t);
            }
        }
        let (f, th) = (flash_at.expect("a flash"), boom_at.expect("thunder"));
        assert!((f / 0.5 - (f / 0.5).round()).abs() * 0.5 < 0.012, "seed {seed}: the flash at {f} is on a beat");
        let gap = (th - f) / 0.5;
        assert!((gap - gap.round()).abs() * 0.5 < 0.012 && (gap.round() == 2.0 || gap.round() == 4.0), "seed {seed}: thunder {gap} beats after the flash");
    }
}

#[test]
fn the_groove_drips_on_the_grid_swings_the_off_steps_and_adds_ghosts() {
    let times = |swing: f32, lock: f32, groove: usize, secs: f32| {
        let mut e = still(0.7);
        e.set(45.0, 0.0, lock, 0.6, 120.0);
        e.set_kit(0, 0, groove, swing, 0, 1.0);
        let mut b = vec![0.0f32; 64];
        let mut out = Vec::new();
        let mut t = 0.0f64;
        for _ in 0..(secs * 48_000.0 / 64.0) as usize {
            let before = e.groove_fired;
            e.render(&mut b, 1);
            t += 64.0 / 48_000.0;
            for _ in before..e.groove_fired {
                out.push(t);
            }
        }
        out
    };
    // Straight, exact (Lock 100): every drip on a sixteenth (0.125 s at 120 bpm), within one block.
    let straight = times(0.0, 1.0, 7, 12.0);
    assert!(straight.len() > 100, "{} drips in 12 s", straight.len());
    for t in &straight {
        let m = t.rem_euclid(0.125);
        assert!(m < 0.0035 || m > 0.1245, "a drip at {t} is off the grid by {m}");
    }
    // Full swing: the odd sixteenths come a third of a sixteenth late (0.0416 s); the even ones stay put.
    let swung = times(1.0, 1.0, 7, 12.0);
    let (mut even, mut odd) = (0, 0);
    for t in &swung {
        let m = t.rem_euclid(0.25);
        if m < 0.0035 || m > 0.2495 {
            even += 1;
        } else if (0.1655..0.1705).contains(&m) {
            odd += 1;
        } else {
            panic!("a swung drip at {t} (m {m}) is on neither the even grid nor the late odd one");
        }
    }
    assert!(even > 20 && odd > 20, "{even} even, {odd} swung");
    // Loose (Lock 0) moves them off the grid; the number of drips is the same pattern.
    let loose = times(0.0, 0.0, 7, 12.0);
    assert!(loose.iter().filter(|t| { let m = t.rem_euclid(0.125); m > 0.006 && m < 0.119 }).count() > 20, "a loose groove wanders off the grid");
    // Ghosts: the Sparse groove has four marked steps a bar (2 s); in a 40 s run there are more drips than that.
    let sparse = times(0.0, 1.0, 6, 40.0);
    assert!(sparse.len() as f32 > 4.0 * 20.0 * 1.4, "{} drips: ghost drips fill the empty steps", sparse.len());
    // And the groove is silent when nothing rains or it is stopped.
    let mut e = still(0.7);
    e.set_kit(0, 0, 4, 0.0, 0, 1.0);
    e.run(false);
    let before = e.groove_fired;
    seconds(&mut e, 4.0, 1);
    assert_eq!(e.groove_fired, before, "stopped: no groove");
}

#[test]
fn the_tunings_keep_to_their_scales() {
    const PENTA: [i32; 5] = [0, 3, 5, 7, 10];
    const WHOLE: [i32; 6] = [0, 2, 4, 6, 8, 10];
    for (tuning, allowed) in [(2usize, &PENTA[..]), (3, &WHOLE[..])] {
        let mut e = engine::Monsoon::new(48_000.0, 5);
        e.set(45.0, 0.0, 1.0, 0.6, 120.0);
        for surface in 0..8 {
            e.set_kit(tuning, surface, 0, 0.0, 2, 1.0);
            for chord in 0..6 {
                e.set_chord(chord);
                for s in 0..16 {
                    let pc = ((e.note_of(s).round() as i32 - 45).rem_euclid(12)) as i32;
                    assert!(allowed.contains(&pc), "tuning {tuning} surface {surface} chord {chord} pad {s}: pitch class {pc}");
                }
            }
        }
    }
}

#[test]
fn the_rows_are_twelve_at_most_and_every_set_is_named() {
    let app = new_app();
    assert_eq!(app.slint_rows().len(), 12);
    assert_eq!(DEFS[P_TUNING].hi as usize + 1, TUNINGS.len());
    assert_eq!(DEFS[P_SURFACE].hi as usize + 1, SURFACES.len());
    assert_eq!(DEFS[P_GROOVE].hi as usize + 1, GROOVES.len());
    assert_eq!(DEFS[P_THUNDER].hi as usize + 1, THUNDERS.len());
    assert_eq!(CHORD_SETS.len(), TUNINGS.len());
}
