//! DREAD's obelisk slide: every control is on a screen, the touch zones are sound, a finger sets what it touches, the
//! platter turns the lit value, both themes paint, the old picture is still there as the Classic layout. Pictures:
//! `DREAD_PICS=<dir>` writes real 800 x 432 PNGs of every screen in both themes.

use super::preset_tests::fresh;
use super::wide::*;
use super::wide_draw::{DARK, LIGHT};
use super::wide_input::{degree_at, degree_note, velocity_at};
use super::*;
use crate::platter::Reading;
use crate::ui_kit::wide_kit::Rect as WRect;

fn wide_app() -> DreadApp {
    let mut a = fresh();
    a.wide_on = true;
    a.browse.refresh(&a.sh);
    a.sync_ui();
    a
}

fn lit_px(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|p| (p[0] as i32 - 0xE9).abs() > 12 || (p[1] as i32 - 0xE4).abs() > 12 || (p[2] as i32 - 0xF2).abs() > 12).count()
}

fn zs(a: &DreadApp, sc: usize) -> Vec<(WRect, Hit)> {
    a.wide_zones(sc)
}

/// A tap in the middle of a zone of screen `sc` (the view parked there).
fn tap(a: &mut DreadApp, sc: usize, h: Hit) {
    a.w.snap(sc);
    let (r, _) = zs(a, sc).into_iter().find(|(_, z)| *z == h).unwrap_or_else(|| panic!("no zone {h:?} on screen {sc}"));
    let (cx, cy) = r.center();
    a.secs += 1.0;
    a.pointer_wide(cx, cy, 0.0);
    a.pointer_wide(-1.0, -1.0, 0.0);
}

fn press(a: &mut DreadApp, x: f32, y: f32) {
    a.secs += 1.0;
    a.pointer_wide(x, y, 0.0);
}
fn lift(a: &mut DreadApp) {
    a.pointer_wide(-1.0, -1.0, 0.0);
}

#[test]
fn the_slide_is_sixteen_screens_of_800() {
    assert_eq!(SPEC.count(), 16);
    assert_eq!(SPEC.canvas_w(), 16 * 800);
    assert_eq!(SECTIONS[0], "HOME");
    assert_eq!(SECTIONS[15], "OUT");
    let a = wide_app();
    assert!(a.wide_modal() && a.platter().is_some(), "the app owns the window and the platter");
    assert!(fresh().platter().is_none(), "Classic leaves both to the shell");
}

#[test]
fn every_control_is_on_a_screen() {
    let a = wide_app();
    let mut reach = vec![false; N_PARAMS];
    for sc in 0..N {
        for (_, h) in zs(&a, sc) {
            match h {
                Hit::Slab(p, _) | Hit::Macro(p) => reach[p] = true,
                Hit::Src(s, _) => reach[mx(s, 0)] = true,
                Hit::Dst(s, _) => reach[mx(s, 1)] = true,
                Hit::Amt(s) => reach[mx(s, 2)] = true,
                _ => {}
            }
        }
    }
    for p in 0..N_PARAMS {
        assert!(reach[p], "control {} {} is on no screen", p, defs()[p].label);
    }
    let all: Vec<Hit> = (0..N).flat_map(|sc| zs(&a, sc).into_iter().map(|(_, h)| h)).collect();
    for i in 0..ui::CHAIN.len() {
        assert!(all.contains(&Hit::Chain(i)), "no block for chain {i}");
    }
    for k in 0..a.browse.n_chips().min(12) {
        assert!(all.contains(&Hit::Cat(k)), "no category chip {k}");
    }
    for h in [Hit::Hero, Hit::PgUp, Hit::PgDn, Hit::Random, Hit::Init, Hit::FavCur, Hit::Audition, Hit::Save] {
        assert!(all.contains(&h), "no key for {h:?}");
    }
    assert_eq!(a.browse.n_chips(), 12, "ALL, FAVS and the ten categories of the bank");
    for sc in 0..N {
        for p in lit_list(sc) {
            assert!(p < N_PARAMS);
        }
    }
}

#[test]
fn the_zones_are_sound() {
    let mut a = wide_app();
    assert!(a.ui.blist.len() > 100, "the whole bank is in the list");
    for scroll in [0usize, 16, 32, 5000] {
        a.bscroll = scroll;
        for sc in 0..N {
            let z = zs(&a, sc);
            for (i, (r, h)) in z.iter().enumerate() {
                assert!(r.x >= 0 && r.x + r.w <= 800 && r.y >= 56 && r.y + r.h <= 358, "{h:?} on {sc} leaves its band: {r:?}");
                assert!(r.w >= 36 && r.h >= 30, "{h:?} on {sc} is too small: {r:?}");
                for (r2, h2) in z.iter().skip(i + 1) {
                    assert!(!r.overlaps(r2), "{h:?} and {h2:?} overlap on {sc}: {r:?} {r2:?}");
                }
            }
        }
    }
    // an empty list (no favourites) still has its keys
    a.browse.set_cat(1);
    a.sync_ui();
    let z = zs(&a, S_PRESETS);
    assert!(z.iter().any(|(_, h)| *h == Hit::Random) && !z.iter().any(|(_, h)| matches!(h, Hit::Preset(_))));
}

#[test]
fn every_screen_paints_in_both_themes_and_differs() {
    let mut a = wide_app();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for dark in [false, true] {
        a.w.dark = dark;
        for sc in 0..N {
            a.secs += 0.5;
            a.w.snap(sc);
            let _ = a.paint_wide(0);
            let px = a.paint_wide(0);
            assert_eq!(px.len(), 800 * 432 * 4);
            let bg = if dark { DARK.paper } else { LIGHT.paper };
            let n = px.chunks_exact(4).filter(|p| ((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32) != bg).count();
            assert!(n > 6_000, "screen {sc} ({dark}) is nearly empty ({n})");
            assert!(!seen.contains(&px), "screen {sc} ({dark}) repeats another");
            seen.push(px);
        }
    }
    let _ = lit_px(&seen[0]);
}

#[test]
fn the_page_pictures_follow_the_controls() {
    let mut a = wide_app();
    let shot = |a: &mut DreadApp, sc: usize| {
        a.w.snap(sc);
        a.secs += 0.5;
        a.paint_wide(0)
    };
    for (sc, p, v0, v1) in [(S_VOICE, P::Glide, 0.1, 0.9), (S_ARP, P::ArpPattern, 0.0, 0.5), (S_OSCA, P::ADetune, 0.1, 0.9), (S_OSCB, P::BWave, 0.0, 0.34), (S_TEXTURE, P::ChoirLevel, 0.0, 0.9), (S_SHAPE, P::Fold, 0.0, 0.8), (S_ENV, P::AmpA, 0.1, 0.8), (S_LFO, P::Lfo1Shape, 0.0, 0.4), (S_ECHO, P::DlyFdbk, 0.1, 0.8), (S_HALL, P::HallDecay, 0.1, 0.9), (S_OUT, P::Width, 0.1, 0.9)] {
        a.sh.set(ix(p), v0);
        let one = shot(&mut a, sc);
        a.sh.set(ix(p), v1);
        let two = shot(&mut a, sc);
        // the picture sits at x 24..232, y 166..302 (OUT: 24..380, 262..342); only its pixels are compared
        let (x0, x1, y0, y1) = if sc == S_OUT { (24, 380, 262, 342) } else { (24, 232, 166, 302) };
        let mut diff = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * 800 + x) * 4;
                if one[i..i + 3] != two[i..i + 3] {
                    diff += 1;
                }
            }
        }
        assert!(diff > 20, "the picture of screen {sc} does not follow {}: {diff}", defs()[ix(p)].label);
    }
    // the filter picture is the measured ladder: closing the cutoff changes it, so does the mode
    a.sh.set(ix(P::Cutoff), 0.9);
    let open = shot(&mut a, S_FILTER);
    a.sh.set(ix(P::Cutoff), 0.3);
    let shut = shot(&mut a, S_FILTER);
    let region = |px: &[u8]| -> Vec<u8> { (166..302).flat_map(|y| px[(y * 800 + 24) * 4..(y * 800 + 232) * 4].to_vec()).collect() };
    assert_ne!(region(&open), region(&shut), "the curve moved");
}

#[test]
fn a_finger_drags_every_slab() {
    let mut a = wide_app();
    let mut n = 0;
    for sc in 2..N {
        for (r, h) in zs(&a, sc) {
            let Hit::Slab(p, hh) = h else { continue };
            if hh == 0.0 || is_pick(p) {
                continue;
            }
            a.w.snap(sc);
            a.sh.set(p, 0.2);
            let (cx, cy) = r.center();
            press(&mut a, cx, cy);
            a.pointer_wide(cx, cy - hh * 0.3, 0.0);
            let v = a.sh.n(p);
            lift(&mut a);
            assert!((v - 0.5).abs() < 0.02, "slab {} went to {v}", defs()[p].label);
            assert_eq!(a.w.lit, p, "the pressed control is lit");
            n += 1;
        }
    }
    assert!(n > 60, "{n}");
}

#[test]
fn a_choice_steps_on_a_tap_and_wraps_and_a_double_tap_resets() {
    let mut a = wide_app();
    let p = ix(P::AWave);
    a.sh.set(p, 0.0);
    let h = Hit::Slab(p, SLAB_H);
    for want in [1, 2, 3, 0] {
        tap(&mut a, S_OSCA, h);
        assert_eq!(a.sh.pick(p), want);
    }
    // two quick taps on a slider go back to the default
    let c = ix(P::Cutoff);
    a.sh.set(c, 0.1);
    a.w.snap(S_FILTER);
    let (r, _) = zs(&a, S_FILTER).into_iter().find(|(_, z)| *z == Hit::Slab(c, SLAB_H)).unwrap();
    let (cx, cy) = r.center();
    for _ in 0..2 {
        a.secs += 0.1;
        a.pointer_wide(cx, cy, 0.0);
        a.pointer_wide(-1.0, -1.0, 0.0);
    }
    assert!((a.sh.n(c) - defs()[c].def).abs() < 1e-4);
}

#[test]
fn the_macros_the_matrix_and_the_chain() {
    let mut a = wide_app();
    // a macro moves sideways
    let m = ix(P::MHeat);
    a.w.snap(S_HOME);
    let (r, _) = zs(&a, S_HOME).into_iter().find(|(_, z)| *z == Hit::Macro(m)).unwrap();
    let (cx, cy) = r.center();
    press(&mut a, cx, cy);
    a.pointer_wide(cx + 68.0, cy, 0.0);
    lift(&mut a);
    assert!(a.sh.n(m) > 0.15 && a.sh.n(m) < 0.25, "{}", a.sh.n(m));
    // the left half of a choice steps back, the right half forward, with wrap
    let (src, dst) = (mx(0, 0), mx(0, 1));
    a.sh.set(src, 0.0);
    a.w.snap(S_MATRIX);
    let z = zs(&a, S_MATRIX);
    let (rs, _) = z.iter().find(|(_, h)| *h == Hit::Src(0, 0)).unwrap();
    press(&mut a, rs.x as f32 + 150.0, rs.y as f32 + 10.0);
    lift(&mut a);
    assert_eq!(a.sh.pick(src), 1);
    press(&mut a, rs.x as f32 + 20.0, rs.y as f32 + 10.0);
    lift(&mut a);
    press(&mut a, rs.x as f32 + 20.0, rs.y as f32 + 10.0);
    lift(&mut a);
    assert_eq!(a.sh.pick(src), N_SRC - 1, "back from OFF wraps to the last source");
    let (rd, _) = z.iter().find(|(_, h)| *h == Hit::Dst(0, 0)).unwrap();
    press(&mut a, rd.x as f32 + 150.0, rd.y as f32 + 10.0);
    lift(&mut a);
    assert_eq!(a.sh.pick(dst), 1 + defs()[dst].def as usize * 0);
    // the amount bar drags
    let amt = mx(0, 2);
    a.sh.set(amt, 0.5);
    let (ra, _) = z.iter().find(|(_, h)| *h == Hit::Amt(0)).unwrap();
    press(&mut a, ra.x as f32 + 100.0, ra.y as f32 + 20.0);
    a.pointer_wide(ra.x as f32 + 100.0 + 54.0, ra.y as f32 + 20.0, 0.0);
    lift(&mut a);
    assert!((a.sh.n(amt) - 0.75).abs() < 0.01, "{}", a.sh.n(amt));
    assert_eq!(a.w.lit, amt);
    // the second matrix screen holds slots 7 to 12
    assert!(zs(&a, S_MTX2).iter().any(|(_, h)| *h == Hit::Amt(11)));
    // a block of the chain mutes and brings back; the filter block takes you to the filter
    let lvl = ix(P::ChoirLevel);
    a.sh.set(lvl, 0.6);
    tap(&mut a, S_OUT, Hit::Chain(3));
    assert!(a.sh.n(lvl) < 0.01);
    tap(&mut a, S_OUT, Hit::Chain(3));
    assert!((a.sh.n(lvl) - 0.6).abs() < 0.01);
    tap(&mut a, S_OUT, Hit::Chain(5));
    assert_eq!(a.w.screen(), S_FILTER);
}

#[test]
fn home_plays_the_scale_and_a_tap_changes_the_view() {
    let mut a = wide_app();
    a.w.snap(S_HOME);
    assert_eq!(degree_at(24.0), 0);
    assert_eq!(degree_at(24.0 + 47.0 * 15.5), 15);
    assert_eq!(degree_at(790.0), 15);
    assert!(velocity_at(60.0) > velocity_at(250.0), "up presses harder");
    // the minor scale from the root: C D# F G G# A# C
    a.sh.set(ix(P::Scale), pick_norm(ix(P::Scale), 1));
    a.sh.set(ix(P::Root), 0.0);
    let n0 = degree_note(&a.sh, 0);
    assert_eq!([0, 2, 3, 4, 7].map(|d| degree_note(&a.sh, d) - n0), [0, 3, 5, 7, 12]);
    let mut p = a.audio_processor().unwrap();
    press(&mut a, 24.0 + 47.0 * 3.5, 150.0);
    for _ in 0..40 {
        let mut buf = vec![0.0f32; 1024];
        p.process(&mut buf, 2, 48_000.0);
    }
    assert!(a.sh.voices.load(Relaxed) > 0 || a.w.hero_note.is_some(), "the finger plays a note");
    assert_eq!(a.w.hero_note, Some(degree_note(&a.sh, 3)));
    // a drag across moves to the next degree
    a.pointer_wide(24.0 + 47.0 * 5.5, 150.0, 0.0);
    assert_eq!(a.w.hero_note, Some(degree_note(&a.sh, 5)));
    lift(&mut a);
    assert_eq!(a.w.hero_note, None);
    assert_eq!(a.w.view, 0, "a drag does not change the view");
    // a tap cycles the five views
    for k in 1..=5 {
        press(&mut a, 400.0, 150.0);
        lift(&mut a);
        assert_eq!(a.w.view, k % 5);
    }
    for v in 0..5 {
        a.w.view = v;
        a.secs += 0.3;
        let px = a.paint_wide(0);
        assert!(px.len() == 800 * 432 * 4);
    }
}

#[test]
fn the_bar_header_and_the_background_travel_and_the_header_keys_work() {
    let mut a = wide_app();
    // a press on a name jumps there, and the view eases in
    press(&mut a, 4.0 + 50.0 * 7.0 + 20.0, 420.0);
    lift(&mut a);
    assert_eq!(a.w.screen(), S_FILTER);
    for _ in 0..80 {
        a.w.glide();
    }
    assert_eq!(a.w.scroll, 7.0 * 800.0);
    // the thumb takes the finger and settles on a screen
    press(&mut a, 10.0, 395.0);
    a.pointer_wide(400.0, 395.0, 0.0);
    assert!(a.w.scroll > 6.0 * 800.0 && a.w.scroll < 9.0 * 800.0, "{}", a.w.scroll);
    lift(&mut a);
    assert_eq!(a.w.target % 800.0, 0.0);
    // a finger on the background drags the slide, relative
    a.w.snap(S_VOICE);
    let z = zs(&a, S_VOICE);
    let (bx, by) = (0..800).step_by(10).flat_map(|x| (60..350).step_by(6).map(move |y| (x as f32 + 5.0, y as f32))).find(|&(x, y)| x > 420.0 && z.iter().all(|(r, _)| !r.contains(x, y))).expect("a bare spot on the screen");
    press(&mut a, bx, by);
    a.pointer_wide(bx - 300.0, by, 0.0);
    assert_eq!(a.w.scroll, 2.0 * 800.0 + 300.0);
    lift(&mut a);
    assert_eq!(a.w.screen(), S_VOICE + 0 + if a.w.target > 2.0 * 800.0 { 0 } else { 0 }.max(0) + 0, "300 of 800 settles back");
    // header: the star and the arrows, the name, the theme
    a.w.snap(S_HOME);
    let name = a.browse.name();
    press(&mut a, 364.0, 28.0);
    lift(&mut a);
    assert_ne!(a.browse.name(), name, "the next arrow loads the next preset");
    let fav = a.browse.current_is_fav();
    press(&mut a, 420.0, 28.0);
    lift(&mut a);
    assert_ne!(a.browse.current_is_fav(), fav);
    press(&mut a, 100.0, 45.0);
    lift(&mut a);
    assert_eq!(a.w.screen(), S_PRESETS);
    let dark = a.w.dark;
    press(&mut a, 620.0, 28.0);
    lift(&mut a);
    assert_ne!(a.w.dark, dark);
    // the arrows are gone far from HOME: a press there is the background
    a.w.snap(S_ENV);
    let before = a.browse.name();
    press(&mut a, 364.0, 28.0);
    lift(&mut a);
    assert_eq!(a.browse.name(), before);
}

#[test]
fn the_preset_screen_does_everything_the_browser_did() {
    let mut a = wide_app();
    a.browse.set_cat(0);
    a.sync_ui();
    let n = a.ui.blist.len();
    assert!(n > 100);
    tap(&mut a, S_PRESETS, Hit::PgDn);
    assert_eq!(a.bscroll, 16);
    tap(&mut a, S_PRESETS, Hit::PgUp);
    assert_eq!(a.bscroll, 0);
    for _ in 0..40 {
        tap(&mut a, S_PRESETS, Hit::PgDn);
    }
    assert_eq!(a.bscroll, (n - 1) / 16 * 16, "the pages stop at the last");
    a.bscroll = 0;
    let target = a.ui.blist[3];
    tap(&mut a, S_PRESETS, Hit::Preset(3));
    assert_eq!(a.browse.loaded(), Some(target));
    let fav = a.browse.current_is_fav();
    tap(&mut a, S_PRESETS, Hit::FavCur);
    assert_ne!(a.browse.current_is_fav(), fav);
    tap(&mut a, S_PRESETS, Hit::Cat(1));
    assert_eq!(a.browse.cat, 1);
    assert!(a.ui.blist.iter().all(|i| a.browse.is_fav(*i)), "FAVS lists the starred");
    tap(&mut a, S_PRESETS, Hit::Cat(4));
    assert_eq!(a.browse.cat, 4);
    let cat = a.browse.categories()[2].clone();
    assert!(a.ui.blist.iter().all(|i| a.browse.preset_category(*i) == cat), "a category lists its own");
    tap(&mut a, S_PRESETS, Hit::Cat(0));
    let on = a.browse.audition();
    tap(&mut a, S_PRESETS, Hit::Audition);
    assert_ne!(a.browse.audition(), on);
    let before = a.browse.anchor();
    tap(&mut a, S_PRESETS, Hit::Random);
    assert!(a.browse.anchor().is_some() && (a.browse.anchor() != before || n == 1));
    tap(&mut a, S_PRESETS, Hit::Save);
    assert!(a.take_preset_request());
    tap(&mut a, S_PRESETS, Hit::Init);
    assert_eq!(a.status, "INIT");
    for (i, d) in defs().iter().enumerate().take(N_STATIC) {
        let _ = (i, d);
    }
}

#[test]
fn the_platter_turns_the_lit_value_and_l1_makes_it_fine() {
    let mut a = wide_app();
    a.w.lit = ix(P::Cutoff);
    a.sh.set(ix(P::Cutoff), 0.5);
    let reading = |angle: f64, touched: bool| Reading { angle, velocity: 0.0, touched, present: true, stamp_us: 0 };
    let mut turn = |a: &mut DreadApp, to: f64, fine: bool| {
        let mut i = Input::default();
        i.shoulders[0] = fine;
        for k in 0..=30 {
            i.platter = reading(to * k as f64 / 30.0, true);
            a.tick(&i);
        }
        i.platter = reading(to, false);
        for _ in 0..10 {
            a.tick(&i);
        }
    };
    let v0 = a.sh.n(ix(P::Cutoff));
    turn(&mut a, std::f64::consts::TAU * 0.25, false);
    let coarse = a.sh.n(ix(P::Cutoff)) - v0;
    assert!(coarse > 0.1, "a quarter turn moves it: {coarse}");
    a.sh.set(ix(P::Cutoff), 0.5);
    a.w.lit = ix(P::Cutoff);
    let _ = a.w.motor;
    let mut b = wide_app();
    b.w.lit = ix(P::Cutoff);
    b.sh.set(ix(P::Cutoff), 0.5);
    turn(&mut b, std::f64::consts::TAU * 0.25, true);
    let fine = b.sh.n(ix(P::Cutoff)) - 0.5;
    assert!(fine > 0.0 && fine < coarse * 0.4, "L1 is finer: {fine} against {coarse}");
    // a choice goes a notch every twelfth of a turn, and the motor feels them
    let mode = ix(P::Mode);
    a.w.lit = mode;
    a.sh.set(mode, 0.0);
    turn(&mut a, std::f64::consts::TAU * 3.2 / 12.0, false);
    assert_eq!(a.sh.pick(mode), 3);
    assert!(matches!(a.platter().unwrap().haptic, crate::platter::Haptic::Detents { .. }));
    // a hand that is not there changes nothing
    let mut i = Input::default();
    i.platter = Reading::default();
    let before = a.sh.pick(mode);
    a.tick(&i);
    assert_eq!(a.sh.pick(mode), before);
}

#[test]
fn r1_the_knobs_the_dpad_and_the_layout_row() {
    let mut a = wide_app();
    let mut i = Input::default();
    i.shoulder_press[1] = true;
    a.tick(&i);
    assert_eq!(a.w.screen(), 1);
    // the D-pad walks the controls of the screen and goes on when it runs off the end
    let mut a = wide_app();
    a.w.snap(S_VOICE);
    let list = lit_list(S_VOICE);
    a.w.lit = list[0];
    let down = Input { navigation_steps: 1, ..Default::default() };
    for k in 1..list.len() {
        a.tick(&down);
        assert_eq!(a.w.lit, list[k]);
    }
    a.tick(&down);
    assert_eq!(a.w.screen(), S_ARP, "walked off the end");
    assert_eq!(a.w.lit, lit_list(S_ARP)[0]);
    // K2 turns the lit control, K2 click resets it
    let p = a.w.lit;
    let before = a.sh.n(p);
    a.tick(&Input { knob2: 3, ..Default::default() });
    assert_ne!(a.sh.n(p), before);
    a.tick(&Input { knob2_press: true, ..Default::default() });
    assert!((a.sh.n(p) - defs()[p].def).abs() < 1e-5);
    // K1 click brings the presets and takes you back; K1 turn moves a screen, L1 + K1 steps presets
    a.w.snap(S_ENV);
    a.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(a.w.screen(), S_PRESETS);
    a.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(a.w.screen(), S_ENV);
    a.tick(&Input { knob1: 1, ..Default::default() });
    assert_eq!(a.w.screen(), S_ENV + 1);
    let name = a.browse.name();
    let mut l1 = Input { knob1: 1, ..Default::default() };
    l1.shoulders[0] = true;
    a.tick(&l1);
    assert_ne!(a.browse.name(), name);
    // the stick goes HOME, and on HOME changes the view
    a.tick(&Input { stick_click: true, ..Default::default() });
    assert_eq!(a.w.screen(), S_HOME);
    a.tick(&Input { stick_click: true, ..Default::default() });
    assert_eq!(a.w.view, 1);
    // the Layout row switches back to the old picture, and the settings carry it
    let rows = a.slint_rows();
    assert_eq!(rows.len(), N_PARAMS + 5);
    assert_eq!(rows[N_PARAMS].0, "Layout");
    a.adjust_setting(N_PARAMS, 1);
    assert!(a.wide().is_none());
    let saved = a.instance_params();
    let mut b = wide_app();
    b.restore_params(&saved);
    assert!(!b.wide_on);
    b.adjust_setting(N_PARAMS, 1);
    assert!(b.wide_on);
    assert_eq!(a.slint_row_shapes().len(), a.slint_rows().len());
    assert!(fresh().wide().is_none());
}

#[test]
fn the_theme_is_kept_and_defaults_to_the_system() {
    let dir = std::env::temp_dir().join(format!("dread-theme-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut b = Browse::new(Some(crate::presets::store::Store::new(dir.clone())));
    assert_eq!(b.dark(), None, "nothing chosen: follow the system");
    b.set_audition(true);
    b.set_dark(true);
    let b2 = Browse::new(Some(crate::presets::store::Store::new(dir.clone())));
    assert_eq!(b2.dark(), Some(true));
    assert!(b2.audition(), "the audition flag shares the file and survives");
    let mut b3 = b2;
    b3.set_dark(false);
    assert_eq!(Browse::new(Some(crate::presets::store::Store::new(dir.clone()))).dark(), Some(false));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_wide_picture_leaves_the_sound_alone() {
    let mut a = wide_app();
    let mut b = fresh();
    let mut pa = a.audio_processor().unwrap();
    let mut pb = b.audio_processor().unwrap();
    let keys = input_with(&[(48, 100), (55, 100)]);
    a.tick(&keys);
    b.tick(&keys);
    let ra = blocks(&mut pa, 30);
    let rb = blocks(&mut pb, 30);
    for k in 0..N {
        a.secs += 0.1;
        a.w.snap(k);
        a.paint_wide(0);
    }
    let ra2 = blocks(&mut pa, 30);
    let rb2 = blocks(&mut pb, 30);
    assert_eq!(ra, rb);
    assert_eq!(ra2, rb2);
}

#[test]
fn the_monolith_reads_the_real_analyser() {
    let mut a = wide_app();
    let mut p = a.audio_processor().unwrap();
    a.w.snap(S_HOME);
    a.secs += 0.5;
    let quiet = a.paint_wide(0);
    a.tick(&input_with(&[(48, 100), (55, 100), (60, 100)]));
    for _ in 0..40 {
        let _ = blocks(&mut p, 6);
        a.secs += 1.0 / 60.0;
        let _ = a.paint_wide(0);
    }
    let loud = a.paint_wide(0);
    assert_ne!(quiet, loud, "the hairlines move with the sound");
    let bands = bands32(&a.ui.viz);
    assert!(bands.iter().any(|b| *b > 0.2), "the analyser has something to show: {bands:?}");
}

fn input_with(notes: &[(u8, u8)]) -> Input {
    let mut i = Input::default();
    for (n, v) in notes {
        i.midi_keys.0[*n as usize] = *v;
    }
    i
}

fn blocks(p: &mut Box<dyn AudioProcessor>, n: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..n {
        p.process(&mut buf, 2, 48_000.0);
        out.extend_from_slice(&buf);
    }
    out
}

#[test]
fn pictures() {
    let Ok(dir) = std::env::var("DREAD_PICS") else { return };
    let mut a = wide_app();
    let mut p = a.audio_processor().unwrap();
    a.tick(&input_with(&[(36, 100), (48, 100), (55, 100), (60, 100)]));
    std::fs::create_dir_all(&dir).unwrap();
    for dark in [false, true] {
        a.w.dark = dark;
        for sc in 0..N {
            a.w.snap(sc);
            let _ = blocks(&mut p, 24);
            for _ in 0..30 {
                a.secs += 1.0 / 60.0;
                let _ = a.paint_wide(0);
            }
            let px = a.paint_wide(0);
            let f = std::fs::File::create(std::path::Path::new(&dir).join(format!("dread-{}-{:02}-{}.png", if dark { "dark" } else { "light" }, sc + 1, SECTIONS[sc].to_lowercase().replace(' ', "")))).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&px).unwrap();
        }
    }
}
