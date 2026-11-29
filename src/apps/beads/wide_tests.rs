//! Tests of the slide: what the finger and the hardware do to the sound's controls, that the picture paints on every
//! screen in both looks, and (in `sound_tests.rs`) that none of it changes a sample.

use super::ui::*;
use super::*;
use crate::ui_kit::wide_kit::Rect;

fn new_app() -> (BeadsApp, Arc<AudioBus>) {
    let audio_bus = Arc::new(AudioBus::new());
    let mut app = BeadsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::clone(&audio_bus), Arc::new(MixerBus::new()));
    app.set_wide(true);
    app.set_dir(scratch());
    (app, audio_bus)
}

/// A folder of its own for every call, so the theme file of one test never reaches another.
fn scratch() -> std::path::PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!("beads-wide-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn mid(r: Rect) -> (f32, f32) {
    (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0)
}

fn frames(app: &mut BeadsApp, n: usize) {
    for _ in 0..n {
        app.tick(&Input::default());
    }
}

fn press(app: &mut BeadsApp, x: f32, y: f32) {
    app.pointer_wide(x, y);
}
fn lift(app: &mut BeadsApp) {
    app.pointer_wide(-1.0, -1.0);
}
fn tap(app: &mut BeadsApp, (x, y): (f32, f32)) {
    press(app, x, y);
    frames(app, 2);
    lift(app);
    frames(app, 2);
}

fn size(app: &BeadsApp) -> f32 {
    app.params.pot(POT_SIZE)
}

#[test]
fn it_opens_on_home_with_pitch_on_the_stick_y() {
    let (app, _) = new_app();
    assert!(app.wide().is_some() && app.wide_modal());
    assert_eq!(app.w.screen(), S_HOME);
    assert_eq!(app.route(0), Some(0), "stick X is Time");
    assert_eq!(app.route(1), Some(3), "stick Y is Pitch, not Size");
    assert_eq!(app.w.dark, touch::system_dark());
}

#[test]
fn throws_hold_while_the_finger_is_on_them_and_restore_when_it_lifts() {
    let (mut app, _) = new_app();
    app.w.snap(S_THROWS);
    app.params.pots[POT_SIZE].set(0.4);
    // FREEZE
    let c = mid(throw_rect(0));
    press(&mut app, c.0, c.1);
    frames(&mut app, 3);
    assert!(app.params.freeze.load(Ordering::Relaxed), "FREEZE held");
    assert_eq!(app.params.seed.load(Ordering::Relaxed), SeedState::Locked as u32, "a throw never presses SEED");
    lift(&mut app);
    frames(&mut app, 3);
    assert!(!app.params.freeze.load(Ordering::Relaxed), "FREEZE let go");
    // DELAY pushes SIZE to the top and puts it back where it was
    let c = mid(throw_rect(1));
    press(&mut app, c.0, c.1);
    frames(&mut app, 3);
    assert!(size(&app) > 0.99, "SIZE thrown to {}", size(&app));
    lift(&mut app);
    frames(&mut app, 3);
    assert!((size(&app) - 0.4).abs() < 0.01, "SIZE restored to {}", size(&app));
    // REVERSE
    let c = mid(throw_rect(2));
    press(&mut app, c.0, c.1);
    frames(&mut app, 3);
    assert!(size(&app) < 0.3);
    lift(&mut app);
    frames(&mut app, 3);
    assert!((size(&app) - 0.4).abs() < 0.01);
}

#[test]
fn seed_unlocks_on_a_tap_and_locks_again_on_a_hold_of_one_and_a_half_seconds() {
    let (mut app, _) = new_app();
    app.w.snap(S_THROWS);
    assert!(app.seed.locked, "it starts locked: free running");
    let (x, y) = mid(SEED_PAD);
    press(&mut app, x, y);
    frames(&mut app, 3);
    assert_eq!(app.params.seed.load(Ordering::Relaxed), SeedState::On as u32, "seeding while the pad is down");
    lift(&mut app);
    frames(&mut app, 3);
    assert!(!app.seed.locked, "a tap unlocks");
    // a short hold does not lock
    press(&mut app, x, y);
    frames(&mut app, 60);
    lift(&mut app);
    frames(&mut app, 3);
    assert!(!app.seed.locked, "1 s is not enough");
    press(&mut app, x, y);
    frames(&mut app, 100);
    assert!(app.seed.locked, "1.5 s locks");
    lift(&mut app);
    frames(&mut app, 3);
    assert!(app.seed.locked, "and letting go keeps it locked");
}

#[test]
fn a_moment_is_stored_by_a_hold_and_recalled_by_a_tap() {
    let (mut app, _) = new_app();
    app.w.snap(S_MOMENTS);
    app.params.pots[POT_TIME].set(0.3);
    app.params.pots[POT_DENSITY].set(0.8);
    let c = mid(moment_rect(2));
    assert!(!app.kit.has_moment(2));
    // a tap on an empty one stores nothing
    tap(&mut app, c);
    assert!(!app.kit.has_moment(2), "a tap does not store");
    // a hold stores
    press(&mut app, c.0, c.1);
    frames(&mut app, 50);
    lift(&mut app);
    frames(&mut app, 2);
    assert!(app.kit.has_moment(2), "a hold stores");
    app.params.pots[POT_TIME].set(0.9);
    app.params.pots[POT_DENSITY].set(0.1);
    tap(&mut app, c);
    assert!((app.params.pot(POT_TIME) - 0.3).abs() < 0.01, "time {}", app.params.pot(POT_TIME));
    assert!((app.params.pot(POT_DENSITY) - 0.8).abs() < 0.01);
    assert_eq!(app.w.mom_on, Some(2));
    assert!(!app.kit.has_moment(5), "another slot is still empty");
}

#[test]
fn routes_point_the_stick_and_hands_at_the_eight_targets() {
    let (mut app, _) = new_app();
    app.w.snap(S_ROUTES);
    for row in 0..4 {
        for t in 0..8 {
            tap(&mut app, mid(route_rect(row, t)));
            assert_eq!(app.route(row), Some(t), "row {row} to target {t}");
        }
    }
    app.set_route(0, 0);
    app.set_route(1, 3);
    assert_eq!((app.route(0), app.route(1)), (Some(0), Some(3)));
}

#[test]
fn the_cloud_plays_the_controls_the_stick_routes_point_at() {
    let (mut app, _) = new_app();
    let (x0, y0, x1, y1) = (CX0 + 1.0, CY0 + 1.0, CX1 - 1.0, CY1 - 1.0);
    press(&mut app, x0, y0);
    let top = pitch_semitones(app.params.pot(POT_PITCH));
    assert!(app.params.pot(POT_TIME) < 0.01, "left is the newest sound");
    app.pointer_wide(x1, y1);
    assert!(app.params.pot(POT_TIME) > 0.99);
    let bottom = pitch_semitones(app.params.pot(POT_PITCH));
    lift(&mut app);
    assert!(top > bottom + 12.0, "the top of the cloud is higher than the bottom ({top} vs {bottom})");
    // pointing X at Reverb moves REVERB and leaves TIME alone
    app.set_route(0, 7);
    let t = app.params.pot(POT_TIME);
    press(&mut app, (x0 + x1) / 2.0, (y0 + y1) / 2.0);
    lift(&mut app);
    assert!((app.params.pot(POT_REVERB) - 0.5).abs() < 0.03);
    assert_eq!(app.params.pot(POT_TIME), t);
}

#[test]
fn a_slider_takes_the_value_where_the_finger_is() {
    let (mut app, _) = new_app();
    app.w.snap(S_MIX);
    let z = zones(S_MIX);
    let (r, sel) = z.iter().find_map(|(r, h)| if let Hit::Slider(s, _, _) = h { Some((*r, *s)) } else { None }).expect("a slider");
    let (x, _) = mid(r);
    press(&mut app, x, r.y as f32 + 1.0);
    lift(&mut app);
    let v = sel.pot().map(|p| app.params.pot(p)).unwrap();
    assert!(v > 0.9, "the top of the track is full ({v})");
    press(&mut app, x, r.y as f32 + r.h as f32 - 1.0);
    lift(&mut app);
    assert!(sel.pot().map(|p| app.params.pot(p)).unwrap() < 0.1);
}

#[test]
fn the_buffer_sets_time_where_it_is_tapped() {
    let (mut app, _) = new_app();
    app.w.snap(S_BUFFER);
    press(&mut app, 28.0 + 744.0 * 0.25, 200.0);
    lift(&mut app);
    assert!((app.params.pot(POT_TIME) - 0.25).abs() < 0.01, "{}", app.params.pot(POT_TIME));
}

#[test]
fn the_bottom_bar_only_travels() {
    let (mut app, _) = new_app();
    let before: Vec<f32> = (0..NUM_POTS).map(|i| app.params.pot(i)).collect();
    let k = 4usize;
    press(&mut app, BAR_X + BAR_W / N as f32 * (k as f32 + 0.5), NAMES_HIT as f32 + 8.0);
    lift(&mut app);
    assert_eq!(app.w.screen(), k);
    frames(&mut app, 200);
    assert_eq!(app.w.scroll, (k * 800) as f32);
    press(&mut app, BAR_X + 10.0, BAR_HIT as f32 + 4.0);
    app.pointer_wide(BAR_X + BAR_W - 10.0, BAR_HIT as f32 + 4.0);
    lift(&mut app);
    assert_eq!(app.w.screen(), N - 1);
    let after: Vec<f32> = (0..NUM_POTS).map(|i| app.params.pot(i)).collect();
    assert_eq!(before, after, "no control moved");
}

#[test]
fn the_moon_swaps_the_look_and_remembers_it() {
    let (mut app, _) = new_app();
    let dir = app.w.dir.clone();
    let was = app.w.dark;
    tap(&mut app, (MOON_X, MOON_Y));
    assert_eq!(app.w.dark, !was);
    assert_eq!(touch::load_theme(&dir), Some(!was), "saved beside the other saves");
    let (mut b, _) = new_app();
    b.set_dir(dir.clone());
    assert_eq!(b.w.dark, !was, "a new app starts in the saved look, whatever the system says");
    tap(&mut b, (MOON_X, MOON_Y));
    assert_eq!(touch::load_theme(&dir), Some(was));
    let (mut c, _) = new_app();
    c.set_dir(dir);
    assert_eq!(c.w.dark, was);
}

#[test]
fn a_bad_theme_file_falls_back_to_the_system() {
    let dir = scratch();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("theme.txt"), "purple").unwrap();
    assert_eq!(touch::load_theme(&dir), None);
    let (mut app, _) = new_app();
    app.set_dir(dir);
    assert_eq!(app.w.dark, touch::system_dark());
}

#[test]
fn the_platter_turns_the_lit_value_and_l1_makes_it_finer() {
    use crate::platter::Reading;
    let turn = |fine: bool| {
        let (mut app, _) = new_app();
        app.w.lit = Selection::Reverb;
        let v0 = app.params.pot(POT_REVERB);
        let mut r = Reading::default();
        r.present = true;
        r.touched = true;
        for i in 0..30 {
            r.angle = i as f64 * 0.05;
            app.ride_platter(&r, fine);
        }
        (app.params.pot(POT_REVERB) - v0).abs()
    };
    let coarse = turn(false);
    let fine = turn(true);
    assert!(coarse > 0.0, "the platter moved the lit value");
    assert!(fine < coarse, "L1 is finer ({fine} vs {coarse})");
}

#[test]
fn the_knobs_walk_the_screens_and_turn_the_lit_value() {
    let (mut app, _) = new_app();
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    frames(&mut app, 200);
    assert_eq!(app.w.screen(), 1, "R1 goes to the next screen");
    app.w.snap(S_GRAINS);
    app.w.lit = Selection::Pitch;
    let v = app.params.pot(POT_PITCH);
    app.tick(&Input { knob2: 3, ..Default::default() });
    assert_ne!(app.params.pot(POT_PITCH), v, "K2 turns the lit value");
}

#[test]
fn every_screen_paints_in_both_looks_and_the_two_looks_differ() {
    let (mut app, _) = new_app();
    for sc in 0..N {
        app.w.snap(sc);
        app.w.dark = false;
        let light = app.paint_wide();
        app.w.dark = true;
        let dark = app.paint_wide();
        assert_eq!(light.len(), 800 * 432 * 4, "screen {sc}");
        assert_eq!(dark.len(), light.len());
        assert_ne!(light, dark, "screen {sc}");
        assert!(light.chunks(4).any(|p| p != &light[0..4]), "screen {sc} is not a flat fill");
        assert_eq!(&light[0..3], &[0xf4, 0xf0, 0xe6], "light paper at the corner of screen {sc}");
        assert_eq!(&dark[0..3], &[0, 0, 0], "dark at the corner of screen {sc}");
    }
}

#[test]
fn the_touch_zones_stay_inside_the_window_above_the_bar() {
    for sc in 0..N {
        let z = zones(sc);
        assert!(!z.is_empty(), "screen {sc} has something to touch");
        for (r, _) in z {
            assert!(r.x as f32 >= 0.0 && (r.x + r.w) as f32 <= 800.0, "screen {sc} zone sticks out sideways");
            assert!((r.y + r.h) as f32 <= BAR_HIT as f32 + 0.5, "screen {sc} zone runs into the bar");
        }
    }
}

#[test]
fn the_picture_changes_while_a_view_scrolls_between_two_screens() {
    let (mut app, _) = new_app();
    app.w.snap(S_HOME);
    let a = app.paint_wide();
    app.w.scroll = 400.0;
    let b = app.paint_wide();
    assert_ne!(a, b);
}

/// Writes every screen in both looks to `PORTAMAX_BEADS_SHOTS` (or the default folder).
#[test]
#[ignore = "writes the screenshots of every screen to /Users/max/Developer/Modulade/beads-real"]
fn screenshots() {
    let dir = std::env::var("PORTAMAX_BEADS_SHOTS").unwrap_or_else(|_| "/Users/max/Developer/Modulade/beads-real".into());
    std::fs::create_dir_all(&dir).unwrap();
    let (mut app, bus) = new_app();
    let source = bus.register("Source");
    app.params.source_l.store(1, Ordering::Relaxed);
    app.params.pots[POT_TIME].set(0.3);
    app.params.pots[POT_SIZE].set(0.35);
    app.params.pots[POT_DENSITY].set(0.7);
    app.params.pots[POT_TIME_AMT].set(0.8);
    app.params.pots[POT_PITCH_AMT].set(0.75);
    app.params.pots[POT_DRY_WET].set(0.6);
    app.params.pots[POT_REVERB].set(0.45);
    let mut p = app.audio_processor().unwrap();
    let mut buffer = vec![0.0f32; 960];
    let mut phase = 0.0f32;
    let mut play = |app: &mut BeadsApp, from: usize, to: usize| {
        for block in from..to {
            *source.lock().unwrap() = (0..480)
                .map(|i| {
                    phase += (180.0 + 60.0 * ((block / 40) % 4) as f32) / 48000.0;
                    0.5 * (phase * std::f32::consts::TAU).sin() * (1.0 - (i as f32 / 480.0) * 0.2)
                })
                .collect();
            p.process(&mut buffer, 2, 48000.0);
            app.tick(&Input::default());
            if block % 2 == 0 {
                let _ = app.paint_wide();
            }
        }
    };
    play(&mut app, 0, 900);
    // a few stored moments, then back to the sound the screens show
    for i in [0usize, 1, 4] {
        app.params.pots[POT_TIME].set(0.1 + i as f32 * 0.2);
        app.store_moment_slot(i);
    }
    app.params.pots[POT_TIME].set(0.3);
    app.w.mom_on = Some(1);
    app.w.sim_hands = [Some(0.3), Some(0.7)];
    play(&mut app, 900, 1100);
    let names = ["home", "inputs", "quality", "grains", "random", "mix", "throws", "routes", "moments", "buffer"];
    for dark in [false, true] {
        app.w.dark = dark;
        for (sc, name) in names.iter().enumerate() {
            app.w.snap(sc);
            app.w.thr = if sc == S_THROWS { Some(2) } else { None };
            let rgba = app.paint_wide();
            let file = std::path::Path::new(&dir).join(format!("beads-{}-{:02}-{}.png", if dark { "dark" } else { "light" }, sc + 1, name));
            let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(file).unwrap()), 800, 432);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
    }
}
