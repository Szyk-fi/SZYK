//! Tests of the wide picture (`plaits_wide.rs`) and the guard that the sound did not change with it.
use super::*;

fn app() -> PlaitsApp {
    PlaitsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
}

fn fnv(buf: &[f32], mut h: u64) -> u64 {
    for v in buf {
        for b in v.to_bits().to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

fn render_buf(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 512];
    for _ in 0..blocks {
        p.process(&mut buf, 1, 48_000.0);
        out.extend_from_slice(&buf);
    }
    out
}

/// Fixed patches played through the processor. The pinned hash is the one the code before the wide picture produced
/// (computed on main 604cf08d with this same function), so the new UI did not touch the sound.
#[test]
fn the_sound_is_bit_exact_with_the_code_before_the_wide_picture() {
    // The Plaits voices keep a global random state, so other tests rendering at the same time would move the noise.
    // The hash is therefore taken in a child process that runs this one test alone.
    const NAME: &str = "apps::plaits::wide_tests::the_sound_is_bit_exact_with_the_code_before_the_wide_picture";
    if std::env::var("PLAITS_HASH_CHILD").is_err() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([NAME, "--exact", "--nocapture", "--test-threads=1"])
            .env("PLAITS_HASH_CHILD", "1")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let got = text.lines().find_map(|l| l.split("SOUND HASH ").nth(1)).unwrap_or_else(|| panic!("the child printed no hash:\n{text}\n{}", String::from_utf8_lossy(&out.stderr)));
        let got = u64::from_str_radix(got.trim().trim_start_matches("0x"), 16).unwrap();
        assert_eq!(got, SOUND_HASH, "the rendered sound changed");
        return;
    }
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for (k, engine) in [0u32, 5, 8, 12, 14, 17, 21].into_iter().enumerate() {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        let pr = Arc::clone(&a.params);
        pr.engine.store(engine, Ordering::Relaxed);
        pr.harmonics.set(0.2 + 0.1 * k as f32);
        pr.timbre.set(0.7 - 0.05 * k as f32);
        pr.morph.set(0.4);
        pr.decay.set(0.6);
        pr.attack.set(0.05);
        pr.release.set(0.2);
        pr.mod_target[0].store(1, Ordering::Relaxed);
        pr.mod_depth[0].set(0.5);
        pr.mod_rate[0].set(3.0);
        pr.mod_target[4].store(2, Ordering::Relaxed);
        pr.mod_depth[4].set(0.4);
        pr.mod_rate[4].set(7.0);
        let held = |i: &[usize]| Input { grid: std::array::from_fn(|n| i.contains(&n)), ..Default::default() };
        a.tick(&held(&[12, 9]));
        h = fnv(&render_buf(&mut p, 24), h);
        pr.poly_mode.store(false, Ordering::Relaxed);
        pr.chord_mode.store(true, Ordering::Relaxed);
        a.tick(&held(&[12]));
        h = fnv(&render_buf(&mut p, 12), h);
        a.tick(&Input::default());
        h = fnv(&render_buf(&mut p, 12), h);
    }
    println!("SOUND HASH {h:#018x}");
}

const SOUND_HASH: u64 = 0xe05d_97d6_4ff1_6d2b;

// ------------------------------------------------------------------------------------------------ the picture

use super::wide::{self, *};
use super::wide_draw::{self, face_px, polyline, DARK, LIGHT, TEXTS};
use crate::apps::pedalboard::canvas::Canvas;
use crate::platter::Reading;

fn wide_app() -> PlaitsApp {
    let mut a = app();
    a.set_wide(true, None);
    a.w.dark = false;
    a
}

fn pal_of(dark: bool) -> wide_draw::Pal {
    if dark { DARK } else { LIGHT }
}

fn press(a: &mut PlaitsApp, x: f32, y: f32) {
    a.pointer_wide(x, y, 0.0);
}
fn lift(a: &mut PlaitsApp) {
    a.pointer_wide(-1.0, -1.0, 0.0);
}
fn tap(a: &mut PlaitsApp, x: f32, y: f32) {
    press(a, x, y);
    lift(a);
}
fn centre(r: &crate::ui_kit::wide_kit::Rect) -> (f32, f32) {
    (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0)
}

/// All the leaves of the old menu.
fn all_controls(a: &PlaitsApp) -> Vec<Selection> {
    a.controller_entries().into_iter().map(|(_, s)| s).collect()
}

#[test]
fn the_zones_stay_inside_their_screen_and_do_not_overlap() {
    for sc in 0..N {
        let zs = zones(sc, 24, 8);
        for (i, (r, h)) in zs.iter().enumerate() {
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= W && r.y + r.h <= BAR_Y, "{} zone {:?} {:?} leaves its screen", SECTIONS[sc], r, h);
            assert!(!r.overlaps(&THEME_RECT) && !r.overlaps(&NOTE_RECT), "{} zone {:?} under a key of the frame", SECTIONS[sc], h);
            for (r2, h2) in zs.iter().skip(i + 1) {
                assert!(!r.overlaps(r2), "{}: {:?} and {:?} overlap", SECTIONS[sc], h, h2);
            }
        }
    }
    assert!(!THEME_RECT.overlaps(&NOTE_RECT));
}

#[test]
fn every_text_is_at_least_14_px_inside_its_screen_and_none_overlap() {
    let mut a = wide_app();
    // a note and a modulator, so the pictures have something to say
    a.params.mod_target[0].store(1, Ordering::Relaxed);
    for dark in [false, true] {
        a.w.dark = dark;
        let p = pal_of(dark);
        for sc in 0..N {
            TEXTS.with(|t| t.borrow_mut().clear());
            let mut c = Canvas::new(W as usize, H as usize);
            a.w.snap(sc);
            a.w_draw_screen(sc, &mut c, &p);
            let texts: Vec<_> = TEXTS.with(|t| t.borrow().clone());
            assert!(!texts.is_empty());
            let mut bad = Vec::new();
            for (i, (s, r, px)) in texts.iter().enumerate() {
                if *px < 14 {
                    bad.push(format!("{s:?} is {px} px"));
                }
                if r.x < 0 || r.x + r.w > W || r.y < 0 || r.y + r.h > BAR_Y {
                    bad.push(format!("{s:?} {r:?} leaves the screen"));
                }
                for (s2, r2, _) in texts.iter().skip(i + 1) {
                    let (a1, b1) = (crate::ui_kit::wide_kit::Rect::new(r.x + 1, r.y + 3, r.w - 2, r.h - 6), crate::ui_kit::wide_kit::Rect::new(r2.x + 1, r2.y + 3, r2.w - 2, r2.h - 6));
                    if a1.overlaps(&b1) {
                        bad.push(format!("{s:?} {r:?} overlaps {s2:?} {r2:?}"));
                    }
                }
            }
            assert!(bad.is_empty(), "{} ({}): {:#?}", SECTIONS[sc], if dark { "dark" } else { "light" }, bad);
        }
        TEXTS.with(|t| t.borrow_mut().clear());
        let mut c = Canvas::new(W as usize, H as usize);
        a.w_draw_frame(&mut c, &p);
        for (s, r, px) in TEXTS.with(|t| t.borrow().clone()) {
            assert!(px >= 14, "{s:?} is {px} px");
            assert!(r.x >= 0 && r.x + r.w <= W && r.y >= 0 && r.y + r.h <= H, "{s:?} {r:?} leaves the window");
        }
    }
}

#[test]
fn every_old_control_has_a_place_on_a_screen() {
    let a = wide_app();
    let mut seen: Vec<Selection> = Vec::new();
    for sc in 0..N {
        let zs = zones(sc, 24, a.params.engine_index());
        for sel in lit_list(sc) {
            assert!(zs.iter().any(|(_, h)| h.sel() == Some(sel)), "{:?} is walked on {} but cannot be touched there", sel, SECTIONS[sc]);
            seen.push(sel);
        }
    }
    for sel in all_controls(&a) {
        assert!(seen.contains(&sel), "{sel:?} of the old menu is on no screen");
    }
    assert!(all_controls(&a).len() >= 40);
}

#[test]
fn a_finger_on_every_slider_and_every_pick_moves_it() {
    for sc in 0..N {
        for (zi, (r, h)) in zones(sc, 24, 8).into_iter().enumerate() {
            let mut a = wide_app();
            a.w.snap(sc);
            let (cx, cy) = centre(&r);
            let what = format!("{} zone {zi} {h:?}", SECTIONS[sc]);
            match h {
                Hit::Slide(sel, span, across) => {
                    let v0 = a.w_norm(sel);
                    let dir = if v0 > 0.5 { -1.0 } else { 1.0 };
                    press(&mut a, cx, cy);
                    assert_eq!(a.w.lit, sel, "{what}: not lit");
                    if across {
                        pointer(&mut a, cx + dir * span * 0.25, cy);
                    } else {
                        pointer(&mut a, cx, cy - dir * span * 0.25);
                    }
                    lift(&mut a);
                    let v1 = a.w_norm(sel);
                    assert!((v1 - v0 - dir * 0.25).abs() < 0.08, "{what}: {v0} -> {v1}");
                }
                Hit::Set(sel, i) => {
                    let n = a.w_pick_count(sel);
                    a.w_set_pick(sel, (i + 1) % n);
                    tap(&mut a, cx, cy);
                    assert_eq!(a.w_pick_index(sel), i, "{what}");
                    assert_eq!(a.w.lit, sel);
                }
                Hit::Step(sel) => {
                    let n = a.w_pick_count(sel) as i32;
                    let i0 = a.w_pick_index(sel) as i32;
                    tap(&mut a, r.x as f32 + r.w as f32 * 0.8, cy);
                    assert_eq!(a.w_pick_index(sel) as i32, (i0 + 1).rem_euclid(n), "{what}: right half");
                    tap(&mut a, r.x as f32 + r.w as f32 * 0.2, cy);
                    assert_eq!(a.w_pick_index(sel) as i32, i0, "{what}: left half");
                }
                Hit::Engine(q) => {
                    a.params.engine.store(8, Ordering::Relaxed);
                    tap(&mut a, cx, cy);
                    assert_eq!(a.params.engine_index(), q, "{what}");
                }
                Hit::Preset(i) => {
                    tap(&mut a, cx, cy);
                    assert!(a.w_preset_on(i), "{what}");
                }
                Hit::Xy => {
                    press(&mut a, r.x as f32 + 4.0, r.y as f32 + r.h as f32 - 4.0);
                    assert!(a.w.touch && a.w_touch_pad().is_some(), "{what}: not playing");
                    assert!(a.params.harmonics.get() < 0.05 && a.params.timbre.get() < 0.05, "{what}: corner");
                    lift(&mut a);
                    assert!(!a.w.touch, "{what}: stuck");
                }
            }
        }
    }
}

fn pointer(a: &mut PlaitsApp, x: f32, y: f32) {
    a.pointer_wide(x, y, 0.0);
}

#[test]
fn every_choice_goes_round_and_every_slider_reads_back() {
    let mut a = wide_app();
    for sel in all_controls(&a) {
        match a.w_kind(sel) {
            Kind::Pick => {
                let n = a.w_pick_count(sel);
                for i in 0..n {
                    a.w_set_pick(sel, i);
                    assert_eq!(a.w_pick_index(sel), i, "{sel:?}");
                }
                assert_eq!(a.w_pick_names(sel).len(), n, "{sel:?} names");
            }
            _ => {
                for v in [0.0f32, 0.3, 1.0] {
                    a.w_set_norm(sel, v);
                    let back = a.w_norm(sel);
                    let tol = match a.w_kind(sel) {
                        Kind::Stepped(lo, hi) => 0.5 / (hi - lo) as f32 + 1e-4,
                        _ => 1e-3,
                    };
                    assert!((back - v).abs() <= tol, "{sel:?} {v} -> {back}");
                }
            }
        }
    }
}

#[test]
fn the_ranges_are_the_menus_own() {
    let mut a = wide_app();
    a.w_set_norm(Selection::HandRange, 1.0);
    assert_eq!(a.expr.hand_range, 36);
    a.w_set_norm(Selection::HandRange, 0.0);
    assert_eq!(a.expr.hand_range, 1);
    a.w_set_norm(Selection::BendRange, 1.0);
    assert_eq!(a.expr.bend_range, 24);
    a.w_set_norm(Selection::ModRate(2), 0.0);
    assert!((a.params.mod_rate[2].get() - 0.05).abs() < 1e-5);
    a.w_set_norm(Selection::ModRate(2), 1.0);
    assert!((a.params.mod_rate[2].get() - 20.0).abs() < 1e-3);
    a.w_set_norm(Selection::ArpRate, 1.0);
    assert!((a.params.arp.rate_hz.get() - 30.0).abs() < 1e-4);
    a.w_set_norm(Selection::Octave, 0.0);
    assert_eq!(a.params.octave.load(Ordering::Relaxed), -4);
    a.w_set_norm(Selection::RollHeight, 1.0);
    assert_eq!(a.params.roll_height.load(Ordering::Relaxed), MAX_ROLL_HEIGHT);
    // a modulator's depth is the menu's 0..1, not a swing either way
    a.w_set_norm(Selection::ModDepth(0), 1.0);
    assert_eq!(a.params.mod_depth[0].get(), 1.0);
    assert_eq!(a.w_pick_count(Selection::ScaleType), SCALE_TYPES.len());
    assert_eq!(a.w_pick_count(Selection::ModTarget(0)), TARGET_COUNT as usize);
}

#[test]
fn the_picture_shows_the_heard_value_not_only_the_knob() {
    let a = wide_app();
    a.params.mod_target[3].store(1, Ordering::Relaxed);
    a.params.mod_depth[3].set(0.5);
    a.params.mod_value[3].set(1.0);
    a.params.harmonics.set(0.25);
    assert!((a.w_eff(0) - 0.75).abs() < 1e-5);
    a.params.mod_value[3].set(-1.0);
    assert!((a.w_eff(0) - 0.0).abs() < 1e-5);
}

#[test]
fn the_theme_follows_the_player_and_is_kept() {
    let dir = std::env::temp_dir().join(format!("plaits-theme-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let mut a = app();
    a.set_wide(true, Some(dir.clone()));
    let first = a.w.dark;
    let (x, y) = centre(&THEME_RECT);
    tap(&mut a, x, y);
    assert_eq!(a.w.dark, !first);
    assert_eq!(load_theme(&dir), Some(!first));
    let mut b = app();
    b.set_wide(true, Some(dir.clone()));
    assert_eq!(b.w.dark, !first, "the kept theme comes back");
    tap(&mut b, x, y);
    assert_eq!(load_theme(&dir), Some(first));
    let _ = std::fs::remove_dir_all(&dir);
}

fn turning(angle0: f64, per_frame: f64, frames: usize, fine: bool) -> Vec<Input> {
    (0..frames)
        .map(|i| Input { platter: Reading { present: true, touched: true, angle: angle0 + per_frame * i as f64, ..Default::default() }, shoulders: [fine, false], ..Default::default() })
        .collect()
}

#[test]
fn the_platter_turns_the_lit_value_and_l1_makes_it_fine() {
    let run = |sel: Selection, fine: bool| {
        let mut a = wide_app();
        a.w.lit = sel;
        let v0 = a.w_norm(sel);
        for i in turning(0.0, 0.05, 60, fine) {
            a.tick(&i);
        }
        (v0, a.w_norm(sel), a)
    };
    let (v0, v1, _) = run(Selection::Harmonics, false);
    assert!(v1 - v0 > 0.1, "the platter turned nothing: {v0} -> {v1}");
    let (f0, f1, _) = run(Selection::Harmonics, true);
    assert!(f1 - f0 > 0.0 && (f1 - f0) < (v1 - v0) * 0.4, "L1 is not fine: {} vs {}", f1 - f0, v1 - v0);
    // a choice goes a notch at a time, a stepped slider too
    let (_, _, a) = run(Selection::VoiceMode, false);
    assert!(!a.params.poly_mode.load(Ordering::Relaxed) || a.w_pick_index(Selection::VoiceMode) == 1);
    let (o0, o1, _) = run(Selection::Octave, false);
    assert!(o1 > o0, "octave {o0} -> {o1}");
    // the motor feels the notches of a choice
    let (_, _, a) = run(Selection::EnvMode, false);
    assert_ne!(a.w.motor, crate::platter::Motor::OFF);
    // and nothing happens without a hand on it
    let mut a = wide_app();
    a.w.lit = Selection::Timbre;
    for _ in 0..30 {
        a.tick(&Input { platter: Reading { present: true, touched: false, angle: 5.0, ..Default::default() }, ..Default::default() });
    }
    assert_eq!(a.params.timbre.get(), 0.5);
}

#[test]
fn the_bar_is_position_only() {
    let mut a = wide_app();
    let before: Vec<_> = all_controls(&a).iter().map(|s| a.w_norm(*s)).collect();
    for k in 0..N {
        tap(&mut a, (SEG_X + k as i32 * SEG_W + SEG_W / 2) as f32, (SEG_Y + 8) as f32);
        assert_eq!(a.w.screen(), k);
        a.w.snap(k);
    }
    let after: Vec<_> = all_controls(&a).iter().map(|s| a.w_norm(*s)).collect();
    assert_eq!(before, after, "the bar changed a value");
    // a drag along the bar travels
    press(&mut a, 40.0, (SEG_Y + 8) as f32);
    pointer(&mut a, 400.0, (SEG_Y + 8) as f32);
    assert!(a.w.scroll > 800.0);
    lift(&mut a);
    assert!((a.w.target / W as f32).fract() == 0.0);
}

#[test]
fn the_hardware_walks_and_turns_the_lit_value() {
    let mut a = wide_app();
    a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!(a.w.screen(), 1);
    assert!(!a.kit.menu, "R1 must not open the old menu");
    a.w.snap(S_TONE);
    a.w.lit = Selection::Harmonics;
    a.tick(&Input { navigation_steps: 1, ..Default::default() });
    assert_eq!(a.w.lit, Selection::Timbre);
    let t0 = a.params.timbre.get();
    a.tick(&Input { knob2: 1, ..Default::default() });
    assert!(a.params.timbre.get() > t0);
    a.tick(&Input { knob2_press: true, ..Default::default() });
    assert_eq!(a.params.timbre.get(), 0.5);
    a.tick(&Input { knob1: 1, ..Default::default() });
    assert_eq!(a.w.screen(), S_TONE + 1);
}

#[test]
fn the_pads_still_play_and_so_do_the_note_key_and_the_picture() {
    let mut a = wide_app();
    let lowest = 12;
    a.tick(&Input { grid: std::array::from_fn(|k| k == lowest), ..Default::default() });
    assert!(a.params.gate.load(Ordering::Relaxed));
    a.tick(&Input::default());
    assert!(!a.params.gate.load(Ordering::Relaxed));
    let (x, y) = centre(&NOTE_RECT);
    press(&mut a, x, y);
    a.tick(&Input::default());
    assert!(a.params.gate.load(Ordering::Relaxed), "the NOTE key plays");
    assert_eq!(a.params.note.get(), a.params.note_for(TOUCH_RANK) as f32);
    lift(&mut a);
    a.tick(&Input::default());
    assert!(!a.params.gate.load(Ordering::Relaxed));
    // HOME's picture plays and turns Harmonics and Timbre
    press(&mut a, 300.0, 150.0);
    a.tick(&Input::default());
    assert!(a.params.gate.load(Ordering::Relaxed));
    assert!((a.params.harmonics.get() - (300.0 - 24.0) / 516.0).abs() < 1e-4);
    lift(&mut a);
}

fn paint_hash(px: &[u8]) -> u64 {
    px.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3))
}

#[test]
fn every_screen_paints_in_both_themes() {
    let mut a = wide_app();
    let mut hashes = Vec::new();
    for dark in [false, true] {
        a.w.dark = dark;
        let p = pal_of(dark);
        for sc in 0..N {
            a.w.snap(sc);
            let px = a.paint_wide(0);
            assert_eq!(px.len(), (W * H * 4) as usize);
            let at = |x: usize, y: usize| ((px[(y * W as usize + x) * 4] as u32) << 16) | ((px[(y * W as usize + x) * 4 + 1] as u32) << 8) | px[(y * W as usize + x) * 4 + 2] as u32;
            assert_eq!(at(2, 2), p.paper, "{} paper", SECTIONS[sc]);
            assert_eq!(at(796, 428), p.paper);
            // the bar names its place
            let ink = px.chunks_exact(4).filter(|q| ((q[0] as u32) << 16 | (q[1] as u32) << 8 | q[2] as u32) == p.ink).count();
            assert!(ink > 500, "{} has almost no ink", SECTIONS[sc]);
            hashes.push(paint_hash(&px));
        }
    }
    let mut u = hashes.clone();
    u.sort();
    u.dedup();
    assert_eq!(u.len(), hashes.len(), "two screens or themes painted the same");
    // half way between two screens is a picture too
    a.w.scroll = 1234.5;
    assert_eq!(a.paint_wide(0).len(), (W * H * 4) as usize);
}

/// pixels of the canvas that are none of the palette's flat colours: the blends an anti-aliased edge leaves
fn blends(c: &Canvas, p: &wide_draw::Pal, r: crate::ui_kit::wide_kit::Rect) -> usize {
    let flat = [p.paper, p.paper2, p.ink, p.dim, p.hair, p.grid, p.ac, p.ac2, p.on, p.on_t];
    let mut n = 0;
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            if !flat.contains(&c.get(x, y)) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn curves_and_diagonals_are_anti_aliased() {
    let p = LIGHT;
    // the primitive: a slanted line leaves blended pixels all along it
    let mut c = Canvas::new(200, 100);
    c.fill(p.paper);
    polyline(&mut c, &[(10.0, 10.0), (190.0, 60.0)], 2.5, p.ac);
    let n = blends(&c, &p, crate::ui_kit::wide_kit::Rect::new(0, 0, 200, 100));
    assert!(n > 180, "no blended pixels along a diagonal ({n})");
    // the screens: a waveform on the scope, the envelope and the half-moon
    let mut a = wide_app();
    {
        let mut w = a.params.waveform.lock().unwrap();
        for (i, v) in w.iter_mut().enumerate() {
            *v = (i as f32 / 256.0 * std::f32::consts::TAU * 2.0).sin() * 0.8;
        }
    }
    a.params.analyzer_type.store(1, Ordering::Relaxed);
    let mut c = Canvas::new(W as usize, H as usize);
    a.w_draw_screen(S_SCOPE, &mut c, &p);
    let n = blends(&c, &p, crate::ui_kit::wide_kit::Rect::new(24, 92, 752, 284));
    assert!(n > 400, "the oscilloscope is not anti-aliased ({n})");
    let mut c = Canvas::new(W as usize, H as usize);
    a.params.attack.set(0.4);
    a.params.sustain.set(0.5);
    a.w_draw_screen(S_ENV, &mut c, &p);
    let n = blends(&c, &p, PIC);
    assert!(n > 60, "the envelope is not anti-aliased ({n})");
    let mut c = Canvas::new(W as usize, H as usize);
    a.w_draw_frame(&mut c, &p);
    let n = blends(&c, &p, THEME_RECT);
    assert!(n > 40, "the theme key is not anti-aliased ({n})");
    // and rectangles at fractional places blend their edge pixels
    let mut c = Canvas::new(20, 20);
    c.fill(p.paper);
    wide_draw::rectf(&mut c, 3.5, 3.0, 4.0, 5.0, p.ink);
    assert_ne!(c.get(3, 4), p.paper);
    assert_ne!(c.get(3, 4), p.ink);
    assert_eq!(c.get(5, 4), p.ink);
}

/// `PLAITS_PICS=<dir>` writes real 800 x 432 PNGs of every screen in both themes, with a chord held and the modulators on.
#[test]
fn pictures() {
    let Ok(dir) = std::env::var("PLAITS_PICS") else { return };
    let mut a = wide_app();
    let mut p = a.audio_processor().unwrap();
    let pr = Arc::clone(&a.params);
    pr.engine.store(12, Ordering::Relaxed);
    pr.harmonics.set(0.45);
    pr.timbre.set(0.6);
    pr.attack.set(0.12);
    pr.decay.set(0.4);
    pr.sustain.set(0.6);
    pr.release.set(0.35);
    for (i, (t, d, r)) in [(1u32, 0.3f32, 0.9f32), (2, 0.45, 1.6), (3, 0.5, 0.6), (0, 0.0, 2.0), (4, 0.4, 5.0), (0, 0.0, 1.0), (0, 0.0, 0.5), (1, 0.2, 0.3), (0, 0.0, 3.0)].into_iter().enumerate() {
        pr.mod_target[i].store(t, Ordering::Relaxed);
        pr.mod_depth[i].set(d);
        pr.mod_rate[i].set(r);
    }
    pr.mod_target[4].store(5, Ordering::Relaxed);
    pr.arp.enabled.store(true, Ordering::Relaxed);
    a.expr.stick_x = play::Target::Harmonics;
    a.expr.stick_y = play::Target::Timbre;
    a.expr.hand_l = play::Target::Colour;
    a.expr.hand_r = play::Target::Pitch;
    let held = Input { grid: std::array::from_fn(|k| [12, 9, 6, 3].contains(&k)), stick: [0.4, -0.3], hands: [0.35, 0.7], mod_wheel: 0.5, aftertouch: 0.25, pitch_bend: 0.3, ..Default::default() };
    a.tick(&held);
    std::fs::create_dir_all(&dir).unwrap();
    for dark in [false, true] {
        a.w.dark = dark;
        for sc in 0..N {
            a.w.snap(sc);
            a.w.lit = lit_list(sc)[0];
            for _ in 0..60 {
                a.tick(&held);
                let _ = render_buf(&mut p, 2);
            }
            let px = a.paint_wide(0);
            let f = std::fs::File::create(std::path::Path::new(&dir).join(format!("plaits-{}-{:02}-{}.png", if dark { "dark" } else { "light" }, sc + 1, SECTIONS[sc].to_lowercase()))).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&px).unwrap();
        }
    }
}
