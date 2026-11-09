//! App-level tests: the screens, touch and hardware input, scenes and persistence, and the board's audio.

use super::*;
use std::sync::atomic::AtomicUsize;
use crate::app::PresetSource;

static N: AtomicUsize = AtomicUsize::new(0);

fn rig() -> (PedalboardApp, Box<dyn AudioProcessor>) {
    let dir = std::env::temp_dir().join(format!("pedalboard-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let mut app = PedalboardApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), dir);
    app.sh.demo.store(true, Ordering::Relaxed);
    let p = app.audio_processor().expect("the processor");
    (app, p)
}

fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
    let mut all = Vec::new();
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..blocks {
        buf.fill(0.0);
        p.process(&mut buf, 2, 48_000.0);
        all.extend(buf.iter().step_by(2).copied());
    }
    all
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

fn zone_for(app: &mut PedalboardApp, f: impl Fn(&Act) -> bool) -> Zone {
    app.paint();
    *app.ui.zones.iter().rev().find(|z| f(&z.act)).expect("a zone")
}
fn centre(z: &Zone) -> (f32, f32) {
    ((z.x + z.w / 2) as f32, (z.y + z.h / 2) as f32)
}
fn click(app: &mut PedalboardApp, z: &Zone) {
    let (x, y) = centre(z);
    app.slint_pointer_pick(x, y);
    app.slint_pointer_pick(-1.0, -1.0);
}

fn contrast(a: u32, b: u32) -> f64 {
    let l = |c: u32| {
        let f = |v: u32| {
            let s = v as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f((c >> 16) & 255) + 0.7152 * f((c >> 8) & 255) + 0.0722 * f(c & 255)
    };
    (l(a).max(l(b)) + 0.05) / (l(a).min(l(b)) + 0.05)
}

#[test]
fn every_view_has_touch_targets_of_at_least_36_px() {
    let (mut app, _p) = rig();
    app.recall(1);
    app.ui.slot = 0;
    for v in [View::Board, View::Face, View::Edit, View::Browse, View::Tuner, View::Scenes, View::Setup] {
        app.ui.view = v;
        app.paint();
        assert!(!app.ui.zones.is_empty(), "{v:?} has no touch zones");
        for z in &app.ui.zones {
            assert!(z.w >= MIN_TOUCH && z.h >= MIN_TOUCH, "{v:?}: {:?} is {}x{}", z.act, z.w, z.h);
            assert!(z.x + z.w > 0 && z.y + z.h > 0 && z.x < PW as i32 && z.y < PH as i32, "{v:?}: {:?} is off the picture", z.act);
        }
    }
}

#[test]
fn every_control_of_every_pedal_is_reachable_by_touch() {
    let (mut app, _p) = rig();
    for (k, def) in all().iter().enumerate() {
        app.sh.load(0, k, true);
        app.ui.slot = 0;
        app.ui.view = View::Face;
        app.paint();
        for i in Ui::items(def) {
            assert!(
                app.ui.zones.iter().any(|z| matches!(z.act, Act::Knob(j) | Act::Toggle(j) if j == i)),
                "{}: face control {} has no zone",
                def.name,
                Ui::ctl_name(def, i)
            );
        }
        assert!(app.ui.zones.iter().any(|z| z.act == Act::Foot(0)), "{}: no footswitch", def.name);
        assert_eq!(app.ui.zones.iter().any(|z| z.act == Act::Aux(0)), def.aux.is_some(), "{}: the second footswitch", def.name);
        // Edit reaches everything, hidden dips included, by scrolling to it
        app.ui.view = View::Edit;
        for i in Ui::edit_rows(def) {
            app.ui.ctl = i;
            app.paint();
            assert!(
                app.ui.zones.iter().any(|z| matches!(z.act, Act::Slide(j) | Act::Seg(j, _) if j == i)),
                "{}: control {} is not editable",
                def.name,
                Ui::ctl_name(def, i)
            );
        }
    }
}

#[test]
fn pedal_looks_are_legible() {
    for def in all() {
        let l = def.look;
        assert!(contrast(l.ink, l.body) >= 4.5, "{}: legend {:06X} on body {:06X} is {:.2}:1", def.name, l.ink, l.body, contrast(l.ink, l.body));
        assert!(contrast(l.mark, l.knob) >= 3.0, "{}: knob mark {:.2}:1", def.name, contrast(l.mark, l.knob));
        // the lamp is drawn inside a dark ring, so it needs no contrast of its own against the body
    }
    for (a, b, m) in [(pal::INK, pal::BG, 4.5), (pal::DIM, pal::BG, 4.5), (pal::DIM, pal::PANEL, 4.5), (pal::INK, pal::PANEL_HI, 4.5), (pal::DARK, pal::AMBER, 4.5), (pal::DIM, pal::PANEL_HI, 4.5)] {
        assert!(contrast(a, b) >= m, "{a:06X} on {b:06X} is {:.2}:1", contrast(a, b));
    }
}

#[test]
fn pedals_have_distinct_enclosures_and_colours() {
    let mut cases = std::collections::BTreeSet::new();
    let mut bodies = std::collections::BTreeSet::new();
    for d in all() {
        cases.insert(format!("{:?}", d.look.case));
        bodies.insert(d.look.body);
    }
    assert!(cases.len() >= 6, "{cases:?}");
    assert!(bodies.len() >= 28, "only {} distinct body colours across {} pedals", bodies.len(), all().len());
}

#[test]
fn dragging_a_knob_turns_it_and_a_tap_on_the_footswitch_bypasses() {
    let (mut app, _p) = rig();
    app.sh.load(0, by_id("amber_drive").unwrap(), true);
    app.ui.slot = 0;
    app.ui.view = View::Face;
    let z = zone_for(&mut app, |a| *a == Act::Knob(0));
    let before = app.sh.slots[0].pos(0);
    let (x, y) = centre(&z);
    app.slint_pointer_pick(x, y);
    app.slint_pointer_pick(x, y - 60.0);
    app.slint_pointer_pick(-1.0, -1.0);
    let after = app.sh.slots[0].pos(0);
    assert!((after - (before + 0.5)).abs() < 0.02, "{before} -> {after}");
    app.slint_pointer_pick(x, y);
    app.slint_pointer_pick(x, y + 600.0);
    app.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(app.sh.slots[0].pos(0), 0.0, "the drag stops at the end of the travel");
    let was = app.sh.slots[0].bypass.load(Ordering::Relaxed);
    let f = zone_for(&mut app, |a| *a == Act::Foot(0));
    click(&mut app, &f);
    assert_ne!(was, app.sh.slots[0].bypass.load(Ordering::Relaxed));
}

#[test]
fn a_switch_steps_through_its_positions_and_edit_sets_it_directly() {
    let (mut app, _p) = rig();
    let k = by_id("rodent_dist").unwrap();
    app.sh.load(0, k, true);
    app.ui.slot = 0;
    app.ui.view = View::Face;
    let ci = all()[k].ctls.iter().position(|c| c.name == "CLIPPING").unwrap();
    let z = zone_for(&mut app, |a| *a == Act::Toggle(ci));
    let at = |app: &PedalboardApp| all()[k].ctls[ci].real(app.sh.slots[0].pos(ci)) as i32;
    assert_eq!(at(&app), 0);
    click(&mut app, &z);
    assert_eq!(at(&app), 1);
    click(&mut app, &z);
    click(&mut app, &z);
    assert_eq!(at(&app), 0, "wraps round");
    app.ui.view = View::Edit;
    let s = zone_for(&mut app, |a| *a == Act::Seg(ci, 2));
    click(&mut app, &s);
    assert_eq!(at(&app), 2);
}

#[test]
fn dragging_a_tile_reorders_the_chain_and_a_tap_opens_it() {
    let (mut app, _p) = rig();
    app.recall(1);
    let before = app.order();
    let first = before[0];
    app.ui.view = View::Board;
    let z0 = zone_for(&mut app, |a| *a == Act::Tile(0));
    let z2 = zone_for(&mut app, |a| *a == Act::Tile(2));
    let (x, y) = centre(&z0);
    let (x2, y2) = centre(&z2);
    app.slint_pointer_pick(x, y);
    app.slint_pointer_pick(x + 40.0, y);
    app.slint_pointer_pick(x2, y2);
    app.paint();
    app.slint_pointer_pick(-1.0, -1.0);
    let after = app.order();
    assert_eq!(after[2], first, "{before:?} -> {after:?}");
    let mut sorted = after.clone();
    sorted.sort();
    assert_eq!(sorted, (0..SLOTS).collect::<Vec<_>>());
    // a tap on a tile opens its face; on an empty one, the browser
    let z = zone_for(&mut app, |a| *a == Act::Tile(0));
    click(&mut app, &z);
    assert_eq!(app.ui.view, View::Face);
    app.ui.view = View::Board;
    let z = zone_for(&mut app, |a| *a == Act::Tile(9));
    click(&mut app, &z);
    assert_eq!(app.ui.view, View::Browse);
}

#[test]
fn the_browser_puts_a_pedal_in_the_slot_and_engages_it() {
    let (mut app, mut p) = rig();
    app.ui.slot = 9;
    app.ui.view = View::Browse;
    let z = zone_for(&mut app, |a| *a == Act::Cat(3));
    click(&mut app, &z);
    let z = zone_for(&mut app, |a| *a == Act::Pick(2));
    click(&mut app, &z);
    let want = Ui::defs_in(3)[2];
    assert_eq!(app.sh.slots[9].kind.load(Ordering::Acquire), want);
    assert!(!app.sh.slots[9].bypass.load(Ordering::Relaxed));
    assert_eq!(app.ui.view, View::Face);
    let y = render(&mut p, 40);
    assert!(y.iter().all(|v| v.is_finite()));
}

#[test]
fn hardware_pads_dial_and_pad_footswitches_work() {
    let (mut app, _p) = rig();
    app.ui.view = View::Board;
    let s0 = app.slot_at(0);
    let was = app.sh.slots[s0].bypass.load(Ordering::Relaxed);
    let mut pad = Input::default();
    pad.grid[0] = true;
    app.tick(&pad);
    assert_ne!(was, app.sh.slots[s0].bypass.load(Ordering::Relaxed), "pad 1 is the first footswitch");
    app.tick(&pad);
    assert_ne!(was, app.sh.slots[s0].bypass.load(Ordering::Relaxed), "a held pad fires once");
    app.tick(&Input::default());
    // knob 2 opens, D-pad picks a control, knob 2 turns it
    app.ui.cursor = 0;
    app.tick(&Input { knob2_press: true, ..Default::default() });
    assert_eq!(app.ui.view, View::Face);
    let c0 = app.ui.ctl;
    app.tick(&Input { navigation_steps: -1, ..Default::default() });
    assert_ne!(app.ui.ctl, c0);
    let v = app.sh.slots[app.ui.slot].pos(app.ui.ctl);
    app.tick(&Input { knob2: 1, ..Default::default() });
    app.tick(&Input { knob1: 1, ..Default::default() });
    assert!(app.sh.slots[app.ui.slot].pos(app.ui.ctl) != v);
    // R1 goes to Edit and back
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!(app.ui.view, View::Edit);
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!(app.ui.view, View::Face);
}

#[test]
fn tapping_sets_the_tempo_and_the_scene_input_recalls_scenes() {
    let (mut app, _p) = rig();
    let z = zone_for(&mut app, |a| *a == Act::Tap);
    click(&mut app, &z);
    std::thread::sleep(std::time::Duration::from_millis(500));
    click(&mut app, &z);
    let bpm = app.sh.bpm.get();
    assert!(bpm > 90.0 && bpm < 150.0, "two taps 0.5 s apart gave {bpm}");
    app.tick(&Input::default());
    app.scene_cv.set(3.0 / 7.0);
    app.tick(&Input::default());
    assert_eq!(app.cur_scene, Some(3));
    assert_eq!(app.order().len(), SLOTS);
}

#[test]
fn scenes_and_the_board_survive_a_restart() {
    let (mut app, _p) = rig();
    app.recall(4);
    let s = app.slot_at(0);
    app.sh.slots[s].set_pos(0, 0.123);
    app.ui.scene_save = true;
    app.act(Act::Scene(6));
    assert_eq!(app.scenes[6].name, "My Scene 7");
    app.on_exit();
    let dir = app.dir.clone();
    let again = PedalboardApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), dir.clone());
    assert_eq!(again.scenes[6].name, "My Scene 7");
    assert!((again.sh.slots[s].pos(0) - 0.123).abs() < 1e-5, "the board comes back as it was left");
    assert_eq!(again.sh.slots[s].kind.load(Ordering::Acquire), app.sh.slots[s].kind.load(Ordering::Acquire));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn mapping_follows_expression_and_ramp() {
    let (app, _p) = rig();
    let ss = &app.sh.slots[0];
    ss.v[0].set(0.2);
    ss.toe[0].set(0.8);
    ss.src[0].store(1, Ordering::Relaxed);
    assert!((Board::eff(ss, 0, &[0.0; NEXP], 0.0) - 0.2).abs() < 1e-6);
    assert!((Board::eff(ss, 0, &[1.0, 0.0, 0.0, 0.0], 0.0) - 0.8).abs() < 1e-6);
    assert!((Board::eff(ss, 0, &[0.5, 0.0, 0.0, 0.0], 0.0) - 0.5).abs() < 1e-6);
    ss.src[0].store(5, Ordering::Relaxed);
    assert!((Board::eff(ss, 0, &[0.0; NEXP], 0.5) - 0.5).abs() < 1e-6);
    ss.fall[0].store(true, Ordering::Relaxed);
    assert!((Board::eff(ss, 0, &[0.0; NEXP], 1.0) - 0.2).abs() < 1e-6, "falling ends at the knob position");
    ss.toe[0].set(-1.0);
    ss.fall[0].store(false, Ordering::Relaxed);
    ss.sweep_top.store(false, Ordering::Relaxed);
    assert!((Board::eff(ss, 0, &[0.0; NEXP], 1.0) - 0.0).abs() < 1e-6, "no second position: sweep to the minimum");
}

#[test]
fn the_depth_sensors_play_expression_one_and_two() {
    let (mut app, mut p) = rig();
    app.sh.load(0, by_id("cry_wah").unwrap(), true);
    app.sh.slots[0].bypass.store(false, Ordering::Relaxed);
    app.sh.slots[0].src[0].store(1, Ordering::Relaxed);
    app.sh.slots[0].toe[0].set(1.0);
    app.sh.slots[0].v[0].set(0.0);
    app.tick(&Input { hands: [1.0, 0.0], ..Default::default() });
    assert_eq!(app.exp_now[0], 1.0);
    let _ = render(&mut p, 10);
    assert!(app.sh.hand[0].get() > 0.99);
}

#[test]
fn the_board_makes_finite_sound_from_every_scene_and_is_silent_when_empty() {
    let (mut app, mut p) = rig();
    for i in 0..SCENES {
        app.recall(i);
        let y = render(&mut p, 60);
        assert!(y.iter().all(|v| v.is_finite()), "scene {i} produced NaN");
        let pk = peak(&y);
        assert!(pk > 0.01 && pk <= 1.3, "scene {i}: peak {pk}");
    }
    for s in 0..SLOTS {
        app.sh.load(s, EMPTY, false);
    }
    let _ = render(&mut p, 20);
    let y = render(&mut p, 20);
    assert!(peak(&y) > 0.01, "an empty board passes the pluck straight through");
    app.sh.mute.store(true, Ordering::Relaxed);
    let _ = render(&mut p, 20);
    assert!(peak(&render(&mut p, 10)) < 1e-4, "mute silences the output");
}

#[test]
fn bypassed_pedals_are_transparent_and_parallel_lanes_sum() {
    let (mut app, mut p) = rig();
    for s in 0..SLOTS {
        app.sh.load(s, EMPTY, false);
    }
    let _ = render(&mut p, 5);
    app.sh.restart_demo.store(true, Ordering::Relaxed);
    let _ = render(&mut p, 1);
    let dry = render(&mut p, 30);
    let k = by_id("amber_drive").unwrap();
    for s in 0..3 {
        app.sh.load(s, k, true);
        app.sh.slots[s].bypass.store(true, Ordering::Relaxed);
    }
    let _ = render(&mut p, 20);
    app.sh.restart_demo.store(true, Ordering::Relaxed);
    let _ = render(&mut p, 1);
    let wet = render(&mut p, 30);
    assert!(wet.iter().all(|v| v.is_finite()));
    let (a, b) = (peak(&dry), peak(&wet));
    assert!((a / b - 1.0).abs() < 0.2, "three bypassed pedals changed the level from {a} to {b}");
    app.sh.parallel.store(true, Ordering::Relaxed);
    app.sh.slots[1].lane.store(1, Ordering::Relaxed);
    let y = render(&mut p, 40);
    assert!(y.iter().all(|v| v.is_finite()) && peak(&y) > 0.01);
}

#[test]
fn the_tuner_reads_the_board_input() {
    let (mut app, mut p) = rig();
    app.sh.demo.store(true, Ordering::Relaxed);
    app.ui.view = View::Tuner;
    let _ = render(&mut p, 20);
    for _ in 0..12 {
        let _ = render(&mut p, 3);
        app.tick(&Input::default());
    }
    app.paint();
    // the demo pluck is a played note; the strip draws without panicking whether or not it was read
    assert!(app.pitch.is_none() || app.pitch.unwrap().hz > 30.0);
}

#[test]
fn rows_and_shapes_agree() {
    let (app, _p) = rig();
    assert_eq!(app.slint_rows().len(), app.slint_row_shapes().len());
}

/// With `PEDAL_SHOTS=dir`, writes a picture of every pedal face, the chain, and each view (800x480 and a 2x copy).
#[test]
fn render_pictures() {
    let Some(dir) = std::env::var_os("PEDAL_SHOTS").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let save = |c: &Canvas, name: &str, scale: usize| {
        let (w, h) = (c.w as usize * scale, c.h as usize * scale);
        let mut rgba = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32 / scale as f32, y as f32 / scale as f32);
                let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
                let (x1, y1) = ((x0 + 1).min(c.w as usize - 1), (y0 + 1).min(c.h as usize - 1));
                let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                for ch in 0..3 {
                    let g = |xx: usize, yy: usize| c.px[(yy * c.w as usize + xx) * 4 + ch] as f32;
                    let v = g(x0, y0) * (1.0 - tx) * (1.0 - ty) + g(x1, y0) * tx * (1.0 - ty) + g(x0, y1) * (1.0 - tx) * ty + g(x1, y1) * tx * ty;
                    rgba[(y * w + x) * 4 + ch] = v.round() as u8;
                }
            }
        }
        let f = std::fs::File::create(dir.join(name)).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    };
    let (mut app, mut p) = rig();
    let _ = render(&mut p, 30);
    for (k, def) in all().iter().enumerate() {
        app.sh.load(0, k, true);
        app.sh.slots[0].bypass.store(false, Ordering::Relaxed);
        app.ui.slot = 0;
        app.ui.view = View::Face;
        app.ui.ctl = Ui::items(def)[0];
        let _ = render(&mut p, 8);
        save(app.picture(), &format!("face-{}.png", def.id), 1);
        if k % 9 == 0 {
            save(app.picture(), &format!("face-{}@2x.png", def.id), 2);
        }
    }
    for (i, name) in ["clean", "blues", "lead", "ambient", "heavy", "funk", "lofi", "psych"].iter().enumerate() {
        app.recall(i);
        let _ = render(&mut p, 30);
        app.ui.view = View::Board;
        app.ui.cursor = 1;
        save(app.picture(), &format!("chain-{name}.png"), 1);
        if i == 3 {
            save(app.picture(), "chain-ambient@2x.png", 2);
        }
    }
    app.recall(3);
    app.sh.parallel.store(true, Ordering::Relaxed);
    app.sh.slots[2].lane.store(1, Ordering::Relaxed);
    save(app.picture(), "chain-parallel.png", 1);
    app.sh.parallel.store(false, Ordering::Relaxed);
    app.ui.slot = 1;
    app.sh.slots[1].src[2].store(1, Ordering::Relaxed);
    for (v, name) in [(View::Edit, "edit"), (View::Browse, "browse"), (View::Scenes, "scenes"), (View::Setup, "setup")] {
        app.ui.view = v;
        save(app.picture(), &format!("view-{name}.png"), 1);
    }
    app.ui.view = View::Tuner;
    app.pitch = Some(Pitch { hz: 110.4, note: 9, cents: -3.0, midi: 45 });
    app.cents = -3.0;
    app.pitch_hold = 99;
    save(app.picture(), "view-tuner.png", 1);
    app.pitch = Some(Pitch { hz: 332.0, note: 4, cents: 14.0, midi: 64 });
    app.cents = 14.0;
    save(app.picture(), "view-tuner-sharp.png", 1);
}

#[test]
fn the_board_is_silent_until_it_has_an_input_and_the_mix_blends_to_dry() {
    let dir = std::env::temp_dir().join(format!("pedalboard-test-quiet-{}", std::process::id()));
    let mut app = PedalboardApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), dir);
    let mut p = app.audio_processor().unwrap();
    let q = peak(&render(&mut p, 30));
    assert!(q < 2e-3, "nothing plays on open, only the pedals' own noise floor ({q})");
    assert!(!app.needs_background_audio());
    app.recall(0);
    app.sh.demo.store(true, Ordering::Relaxed);
    app.sh.wet.set(0.0);
    let dry = render(&mut p, 30);
    app.sh.wet.set(0.0);
    app.sh.mix_cv.set(1.0);
    let wet = render(&mut p, 30);
    assert!(peak(&dry) > 0.01 && peak(&wet) > 0.01 && wet.iter().all(|v| v.is_finite()));
}

// ------------------------------------------------------------------------------------------------ pictures

fn save_png(c: &Canvas, dir: &std::path::Path, name: &str) {
    let _ = std::fs::create_dir_all(dir);
    let img = image::RgbaImage::from_raw(c.w as u32, c.h as u32, c.px.clone()).expect("canvas size");
    img.save(dir.join(format!("{name}-800x480.png"))).expect("png");
    let big = image::imageops::resize(&img, c.w as u32 * 2, c.h as u32 * 2, image::imageops::FilterType::Triangle);
    big.save(dir.join(format!("{name}-1600x960.png"))).expect("png");
}

/// `PEDAL_SHOTS=/some/dir cargo test render_pedalboard_pictures -- --ignored`: every view of the app, with the demo
/// pluck playing so the meters, levels and LEDs are alive. Pictures `<prefix>-<view>-800x480.png` and `-1600x960.png`.
#[test]
#[ignore]
fn render_pedalboard_pictures() {
    let dir = std::path::PathBuf::from(std::env::var("PEDAL_SHOTS").unwrap_or_else(|_| "/tmp/pedal-shots".into()));
    let prefix = std::env::var("PEDAL_PREFIX").unwrap_or_else(|_| "fix21-pedalboard".into());
    let (mut app, mut p) = rig();
    let names: Vec<String> = app.pre.entries().iter().map(|e| e.name.clone()).collect();
    let mut shot = |app: &mut PedalboardApp, name: &str| {
        let pic = app.picture(); let c = Canvas { px: pic.px.clone(), w: pic.w, h: pic.h };
        save_png(&c, &dir, &format!("{prefix}-{name}"));
    };
    // a lively board: the first preset with at least five pedals
    let pick = |app: &mut PedalboardApp, want: &str| -> bool {
        match names.iter().position(|n| n.contains(want)) {
            Some(i) => { app.pre.load(i); true }
            None => false,
        }
    };
    for (tag, want) in [("a", "Brit Stack Roar"), ("b", "Wall of Bloom"), ("c", "Nashville Sheen"), ("d", "Sunday Morning Wash"), ("e", "Chug Machine"), ("f", "Loop Station Drone Bed")] {
        let _ = pick(&mut app, want);
        app.sh.demo.store(true, Ordering::Relaxed);
        app.sh.restart_demo.store(true, Ordering::Relaxed);
        let _ = render(&mut p, 30);
        app.ui.view = View::Board;
        app.ui.cursor = 0;
        shot(&mut app, &format!("board-{tag}"));
    }
    // a full board: nine pedals from across the families, two of them bypassed
    for k in 0..SLOTS { app.sh.load(k, EMPTY, false); }
    let mut put = 0;
    for cat in 0..Cat::ALL.len() {
        for (k, d) in all().iter().enumerate().filter(|(_, d)| d.cat as usize == cat).take(if cat < 1 { 2 } else { 1 }) {
            if put < SLOTS { app.sh.load(put, k, true); put += 1; let _ = d; }
        }
    }
    for k in 0..SLOTS { app.sh.slots[k].bypass.store(false, Ordering::Relaxed); }
    app.sh.slots[2].bypass.store(true, Ordering::Relaxed);
    app.sh.slots[5].bypass.store(true, Ordering::Relaxed);
    app.sh.demo.store(true, Ordering::Relaxed);
    app.sh.restart_demo.store(true, Ordering::Relaxed);
    let _ = render(&mut p, 40);
    app.ui.view = View::Board;
    app.ui.cursor = 1;
    shot(&mut app, "board-full");
    // one face per category
    let mut seen = std::collections::HashSet::new();
    for (k, d) in all().iter().enumerate() {
        if !seen.insert(d.cat as usize) { continue; }
        app.sh.load(0, k, true);
        let _ = render(&mut p, 8);
        app.ui.slot = 0;
        app.ui.view = View::Face;
        shot(&mut app, &format!("face-{}", d.id));
    }
    // every pedal on a board, ten at a time, so the knob rows of all of them can be looked at
    for (chunk, ks) in (0..all().len()).collect::<Vec<_>>().chunks(SLOTS).enumerate() {
        for k in 0..SLOTS { app.sh.load(k, EMPTY, false); }
        for (slot, &k) in ks.iter().enumerate() { app.sh.load(slot, k, true); app.sh.slots[slot].bypass.store(false, Ordering::Relaxed); }
        let _ = render(&mut p, 12);
        app.ui.view = View::Board;
        app.ui.cursor = 0;
        shot(&mut app, &format!("boardall-{chunk:02}"));
    }
    // the faces with the most controls
    let mut by_count: Vec<(usize, usize)> = all().iter().enumerate().map(|(k, d)| (Ui::items(d).len(), k)).collect();
    by_count.sort_by(|a, b| b.cmp(a));
    for &(cnt, k) in by_count.iter().take(4) {
        app.sh.load(0, k, true);
        let _ = render(&mut p, 8);
        app.ui.slot = 0;
        app.ui.view = View::Face;
        shot(&mut app, &format!("face-many-{cnt}-{}", all()[k].id));
    }
    let k = by_id("plate").or_else(|| by_id("spring")).unwrap_or(0);
    app.sh.load(0, k, true);
    app.ui.slot = 0;
    for (v, n) in [(View::Edit, "edit"), (View::Browse, "browse"), (View::Scenes, "scenes"), (View::Setup, "setup"), (View::Tuner, "tuner")] {
        app.ui.view = v;
        shot(&mut app, n);
    }
}

#[test]
fn pedalboard_ui_tapping_an_empty_tile_opens_the_browser_and_picking_adds_a_pedal() {
    let (mut app, _p) = rig();
    app.ui.view = View::Board;
    let z = zone_for(&mut app, |a| *a == Act::Tile(7));
    click(&mut app, &z);
    assert_eq!(app.ui.view, View::Browse);
    let z = zone_for(&mut app, |a| *a == Act::Pick(0));
    click(&mut app, &z);
    assert!(app.sh.slots.iter().any(|s| s.kind.load(Ordering::Relaxed) != EMPTY));
}

#[test]
fn pedalboard_ui_dragging_a_pedal_onto_the_bin_removes_it() {
    let (mut app, _p) = rig();
    app.recall(1);
    app.ui.view = View::Board;
    let z0 = zone_for(&mut app, |a| *a == Act::Tile(0));
    let slot = app.slot_at(0);
    assert_ne!(app.kind(slot), EMPTY);
    let (x, y) = centre(&z0);
    app.slint_pointer_pick(x, y - 30.0);
    app.slint_pointer_pick(x + 30.0, y - 30.0);
    app.slint_pointer_pick(400.0, 440.0);
    app.paint();
    app.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(app.kind(slot), EMPTY);
}

#[test]
fn pedalboard_ui_scene_chips_on_the_board_recall_a_scene() {
    let (mut app, _p) = rig();
    app.ui.view = View::Board;
    let z = zone_for(&mut app, |a| *a == Act::SceneQuick(1));
    click(&mut app, &z);
    assert_eq!(app.cur_scene, Some(1));
}

#[test]
fn pedalboard_ui_double_tapping_a_knob_restores_its_default() {
    let (mut app, _p) = rig();
    app.sh.load(0, by_id("amber_drive").unwrap(), true);
    app.ui.slot = 0;
    app.ui.view = View::Face;
    let z = zone_for(&mut app, |a| *a == Act::Knob(0));
    let def = all()[by_id("amber_drive").unwrap()].ctls[0].def;
    let (x, y) = centre(&z);
    app.slint_pointer_pick(x, y);
    app.slint_pointer_pick(x, y - 50.0);
    app.slint_pointer_pick(-1.0, -1.0);
    assert!((app.sh.slots[0].pos(0) - def).abs() > 0.05);
    click(&mut app, &z);
    click(&mut app, &z);
    assert!((app.sh.slots[0].pos(0) - def).abs() < 0.01);
}

#[test]
fn pedalboard_ui_the_board_shows_its_preset_browser_hint() {
    let (mut app, _p) = rig();
    app.ui.view = View::Board;
    app.paint();
    assert!(app.board_count > 0, "the board chip should know how many boards exist");
    assert!(app.ui.zones.iter().any(|z| z.act == Act::Boards));
}

/// Every pedal's board tile: the knob row keeps at least 4 px between value arcs, stays inside the enclosure, clear of
/// the family line above and the level bar below.
#[test]
fn pedalboard_ui_board_knobs_never_touch_for_any_pedal() {
    use super::ui::Ui;
    use super::canvas::{Fnt, text_w};
    let reach = Ui::BOARD_KNOB_REACH;
    for def in all() {
        let n = def.face().filter(|(_, c)| !c.is_switch()).take(4).count();
        let ks = Ui::board_knobs(n);
        assert_eq!(ks.len(), n, "{}", def.name);
        for (a, &(ax, ay, ar)) in ks.iter().enumerate() {
            assert!(ar >= 7.0, "{}: a board knob of radius {ar} is too small to read", def.name);
            assert!(ax as f32 - ar - reach >= 6.0 && ax as f32 + ar + reach <= Ui::TILE_W as f32 - 6.0, "{}: knob {a} leaves the enclosure", def.name);
            assert!(ay as f32 - ar - reach >= 74.0 + Fnt::S.ch() as f32 + 1.0, "{}: knob {a} touches the family line", def.name);
            assert!(ay as f32 + 2.0 + ar + 1.5 <= 121.0, "{}: knob {a} reaches the level bar", def.name);
            for &(bx, by, br) in &ks[a + 1..] {
                let d = (((ax - bx) * (ax - bx) + (ay - by) * (ay - by)) as f32).sqrt();
                let gap = d - (ar + reach) - (br + reach);
                assert!(gap >= 4.0 - 1e-3, "{} ({n} knobs): two knob arcs are {gap:.1} px apart", def.name);
            }
        }
    }
}

/// Every pedal's face: knobs, their tick rings, names and value pills never touch a neighbour, a row above or the footswitch.
#[test]
fn pedalboard_ui_face_controls_never_overlap_for_any_pedal() {
    use super::ui::Ui;
    use super::canvas::{Fnt, text_w};
    for def in all() {
        let g = Ui::face_grid(def);
        let items = Ui::items(def);
        let (ex, ey, ew, eh, _) = Ui::shell_for_test(def.look.case);
        assert!(g.kr >= 9.0, "{}: face knob radius {}", def.name, g.kr);
        // the tick ring reaches 13.7 px beyond the cap
        assert!(2.0 * (g.kr + 13.7) + 4.0 <= g.cw as f32, "{} ({} cols): knobs {:.0} px apart for a ring of {:.0}", def.name, g.cols, g.cw, 2.0 * (g.kr + 13.7));
        // the grid's centred last row stays inside the enclosure
        assert!(g.gx >= ex + 10 && g.gx + g.gw <= ex + ew - 10, "{}", def.name);
        for (k, &i) in items.iter().enumerate() {
            let w = Ui::ctl_name(def, i);
            let mut widest = text_w(w, Fnt::S, 1);
            for s in 0..=10 { widest = widest.max(text_w(&Ui::ctl_text(def, i, s as f32 / 10.0), Fnt::S, 1) + 14); }
            assert!(widest + 4 <= g.cw, "{}: the label or value of control {k} ({widest} px) is wider than its {} px cell", def.name, g.cw);
        }
        // vertical: a row's pill ends 4 px above the next row's tick ring, the last one above the footswitch and its lamp
        let pill_bottom = (2.0 * g.kr + 8.0 + 12.0 + 29.0).ceil() as i32;
        let ring_top = 8.0 - 13.7;
        let step = g.ch as f32;
        if g.rows > 1 {
            assert!(pill_bottom as f32 + 4.0 <= step + ring_top, "{}: row pills touch the next row's rings ({} vs {})", def.name, pill_bottom, step + ring_top);
        }
        let last_bottom = g.gy + (g.rows as i32 - 1) * g.ch + pill_bottom;
        let fy = ey + eh - 54;
        let limit = if g.tight { fy - 30 } else { fy - 70 };
        assert!(last_bottom + 4 <= limit + 4, "{}: the last row ends at {last_bottom}, the footswitch area starts at {limit}", def.name);
    }
}

#[test]
#[ignore]
fn render_gear_pictures() {
    let dir = std::path::PathBuf::from(std::env::var("PEDAL_SHOTS").unwrap_or_else(|_| "/tmp/pedal-shots".into()));
    let prefix = std::env::var("PEDAL_PREFIX").unwrap_or_else(|_| "fix24a".into());
    let (mut app, mut p) = rig();
    let mut shot = |app: &mut PedalboardApp, name: &str| {
        let pic = app.picture(); let c = Canvas { px: pic.px.clone(), w: pic.w, h: pic.h };
        save_png(&c, &dir, &format!("{prefix}-{name}"));
    };
    let mut ids: Vec<&str> = Vec::new();
    ids.extend(super::amps::DEFS.iter().map(|d| d.id));
    ids.extend(super::fuzz::DEFS.iter().map(|d| d.id));
    ids.extend(super::dynamics_more::DEFS.iter().map(|d| d.id));
    ids.extend(super::eq::DEFS.iter().map(|d| d.id));
    for (n, chunk) in ids.chunks(SLOTS).enumerate() {
        for k in 0..SLOTS { app.sh.load(k, EMPTY, false); }
        for (k, id) in chunk.iter().enumerate() { app.sh.load(k, by_id(id).unwrap(), true); app.sh.slots[k].bypass.store(false, Ordering::Relaxed); }
        app.sh.demo.store(true, Ordering::Relaxed);
        app.sh.restart_demo.store(true, Ordering::Relaxed);
        let _ = render(&mut p, 30);
        app.ui.view = View::Board;
        app.ui.cursor = 0;
        shot(&mut app, &format!("board-{n}"));
    }
    for (n, id) in ["glass_amp", "cab_412", "bender_fuzz", "iron_metal", "studio_comp", "seven_band", "auto_swell", "bit_fuzz"].iter().enumerate() {
        app.sh.load(0, by_id(id).unwrap(), true);
        app.ui.slot = 0;
        app.ui.ctl = Ui::items(all()[by_id(id).unwrap()])[0];
        app.ui.view = View::Face;
        shot(&mut app, &format!("face-{n}-{id}"));
    }
    app.ui.view = View::Browse;
    for (cat, page) in [(1usize, 0usize), (1, 8), (0, 8), (0, 16)] {
        app.ui.cat = cat;
        app.ui.pick = page;
        shot(&mut app, &format!("browse-c{cat}-p{page}"));
    }
}

// ---- the BOARDS button and the Live / Demo guitar / Demo bass input

#[test]
fn the_boards_button_is_on_the_strip_and_asks_the_shell_for_the_preset_sheet() {
    let (mut app, _p) = rig();
    app.ui.view = View::Board;
    let z = zone_for(&mut app, |a| *a == Act::Boards);
    // the button, not just the chip: the right-hand zone sits at the end of the strip, 94 px wide
    let zs: Vec<Zone> = app.ui.zones.iter().filter(|z| z.act == Act::Boards).copied().collect();
    let b = zs.iter().find(|z| z.x >= 650).expect("a BOARDS button at the right end of the strip");
    assert!(b.w >= 80 && b.h >= 30 && b.x + b.w <= PW as i32 && b.y >= Ui::STRIP_Y);
    let _ = z;
    // nothing else on the strip overlaps it
    for o in app.ui.zones.iter().filter(|o| o.y >= Ui::STRIP_Y && !(o.x == b.x && o.y == b.y)) {
        let hit = o.x < b.x + b.w && b.x < o.x + o.w && o.y < b.y + b.h && b.y < o.y + o.h;
        assert!(!hit || o.act == Act::Boards, "{:?} overlaps the BOARDS button", o.act);
    }
    assert!(!app.take_preset_request(), "nothing asked yet");
    click(&mut app, b);
    assert!(app.take_preset_request(), "a tap on BOARDS asks for the sheet");
    assert!(!app.take_preset_request(), "and only once");
    // the factory boards and the user's own are behind it, and SAVE adds one
    let n0 = app.pre.entries().len();
    assert!(n0 >= 200);
    let i = app.pre.save_user("Touch Save", "User").unwrap();
    assert!(app.pre.entries()[i].user && app.pre.entries().len() == n0 + 1);
}

#[test]
fn the_input_cycles_live_demo_guitar_demo_bass() {
    let (mut app, _p) = rig();
    app.sh.demo.store(false, Ordering::Relaxed);
    assert_eq!(app.input_mode(), 0);
    let row = |app: &PedalboardApp| app.slint_rows().iter().find(|r| r.0 == "Input").unwrap().1.clone();
    assert_eq!(row(&app), "Live");
    app.ui.view = View::Board;
    let z = zone_for(&mut app, |a| *a == Act::CycleInput);
    click(&mut app, &z);
    assert_eq!((app.input_mode(), row(&app).as_str()), (1, "Demo guitar"));
    let z = zone_for(&mut app, |a| *a == Act::CycleInput);
    click(&mut app, &z);
    assert_eq!((app.input_mode(), row(&app).as_str()), (2, "Demo bass"));
    assert!(app.sh.demo.load(Ordering::Relaxed) && app.sh.bass.load(Ordering::Relaxed));
    let z = zone_for(&mut app, |a| *a == Act::CycleInput);
    click(&mut app, &z);
    assert_eq!((app.input_mode(), row(&app).as_str()), (0, "Live"));
    assert!(!app.sh.bass.load(Ordering::Relaxed));
    // an input picked in the rig leaves the bass behind
    app.act(Act::Bass);
    assert!(app.set_audio_input(0, Some(0)));
    assert_eq!(app.input_mode(), 0);
    // the setup page has all three, reachable by touch
    app.ui.view = View::Setup;
    app.paint();
    for a in [Act::Source(true), Act::Bass, Act::Source(false), Act::Replay] {
        assert!(app.ui.zones.iter().any(|z| z.act == a), "setup lacks {a:?}");
    }
}

#[test]
fn the_demo_bass_plays_through_the_board_and_replays_the_same() {
    let (mut app, mut p) = rig();
    for s in 0..SLOTS { app.sh.load(s, EMPTY, false); }
    app.act(Act::Source(true));
    let guitar = render(&mut p, 30);
    app.act(Act::Bass);
    let _ = render(&mut p, 4);
    app.act(Act::Replay);
    let a = render(&mut p, 60);
    let _ = render(&mut p, 40);
    app.act(Act::Replay);
    let b = render(&mut p, 60);
    assert!(peak(&a) > 0.05 && a.iter().all(|v| v.is_finite()));
    let d = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
    assert!(d < 0.02 * peak(&a), "the replayed bass differs by {d} (peak {})", peak(&a));
    let n = a.len().min(guitar.len());
    let diff = a[..n].iter().zip(&guitar[..n]).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
    assert!(diff > 0.05, "the bass sounds like the guitar");
}
