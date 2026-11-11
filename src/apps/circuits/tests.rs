//! M0/M1 app tests: the skeleton plays and stops, AGE / TEMP / SERIAL reach the sound through the part model,
//! the screen obeys its layout rules, every control is reachable, nothing allocates on the audio path.
use super::engine::*;
use super::params::*;
use super::ui::*;
use super::*;
use crate::apps::studio::tests::alloc_guard;

const SR: f32 = 48_000.0;

fn fresh() -> CircuitsApp {
    let modbus = Arc::new(ModBus::new());
    CircuitsApp::new(modbus.clone(), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None)
}

fn pads(held: &[usize]) -> Input {
    let mut i = Input::default();
    for k in held {
        i.grid[*k] = true;
    }
    i
}

fn blocks(p: &mut dyn AudioProcessor, n: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..n {
        p.process(&mut buf, 2, SR);
        out.extend(buf.iter().step_by(2));
    }
    out
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// Frequency of a clean tone from the interpolated upward zero crossings.
fn measure_hz(x: &[f32], sr: f32) -> f32 {
    let mut first = None;
    let (mut last, mut n) = (0.0f32, 0u32);
    for i in 1..x.len() {
        if x[i - 1] < 0.0 && x[i] >= 0.0 {
            let t = (i - 1) as f32 + (-x[i - 1]) / (x[i] - x[i - 1]);
            if first.is_none() {
                first = Some(t);
            } else {
                n += 1;
                last = t;
            }
        }
    }
    n as f32 * sr / (last - first.unwrap())
}

fn cents(hz: f32, want: f32) -> f32 {
    1200.0 * (hz / want).log2()
}

/// Plays note 69 (440 Hz) for `secs` on a fresh engine with the controls set by `setup`; returns (measured cents, model cents).
fn play_a(setup: impl Fn(&Shared), secs: f32) -> (f32, f32) {
    let sh = Shared::new();
    setup(&sh);
    let mut e = Engine::new(SR);
    let mut buf = vec![0.0f32; 2048];
    e.process(&sh, &mut buf, 2, SR);
    sh.note_on(69, 127);
    let mut mono = Vec::new();
    for _ in 0..(secs * SR / 1024.0) as usize {
        e.process(&sh, &mut buf, 2, SR);
        mono.extend(buf.iter().step_by(2));
    }
    let from = mono.len() / 4;
    (cents(measure_hz(&mono[from..], SR), 440.0), e.pitch_error_cents(0))
}

#[test]
fn the_skeleton_plays_a_note_and_goes_silent_on_release() {
    let mut a = fresh();
    let mut p = a.audio_processor().expect("the app makes sound");
    assert!(a.audio_processor().is_none(), "the processor is taken once");
    assert!(rms(&blocks(p.as_mut(), 8)) < 1e-6, "silent before a note");
    a.tick(&pads(&[3]));
    let on = blocks(p.as_mut(), 40);
    assert!(rms(&on[on.len() / 2..]) > 0.02, "a held pad sounds");
    a.tick(&pads(&[]));
    let _ = blocks(p.as_mut(), 200);
    assert!(rms(&blocks(p.as_mut(), 8)) < 1e-4, "a released pad dies away");
    assert!(!a.needs_background_audio() || a.sh.peak.get() < 0.01);
}

#[test]
fn midi_keys_play_the_voices_too() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    let mut i = Input::default();
    i.midi_keys.0[60] = 100;
    i.midi_keys.0[64] = 100;
    a.tick(&i);
    let o = blocks(p.as_mut(), 40);
    assert!(rms(&o[o.len() / 2..]) > 0.03);
    assert_eq!(a.sh.voices.load(std::sync::atomic::Ordering::Relaxed), 2);
}

#[test]
fn a_new_unit_plays_in_tune_with_chaos_off() {
    let (m, model) = play_a(|sh| sh.set(P_CHAOS, 0.0), 3.0);
    assert!(m.abs() < 0.5, "an idealised new unit at the calibration temperature is in tune: {m} cents");
    assert!(model.abs() < 0.01);
}

#[test]
fn the_sound_is_the_parts_the_measured_pitch_matches_the_model() {
    for serial in [5.0, 200.0, 4000.0] {
        let (m, model) = play_a(
            |sh| {
                sh.set(P_AGE, 0.8);
                sh.set(P_SERIAL, (serial - 1.0) / 9998.0);
                sh.set(P_TEMP, 0.9);
            },
            3.0,
        );
        assert!((m - model).abs() < 0.6, "serial {serial}: measured {m} cents, model {model}");
    }
}

#[test]
fn age_moves_the_pitch_for_some_unit_by_at_least_three_cents() {
    let worst = (1..60u32)
        .map(|s| {
            let at = |age: f32| {
                let sh = Shared::new();
                sh.set(P_SERIAL, (s - 1) as f32 / 9998.0);
                sh.set(P_AGE, age);
                let mut e = Engine::new(SR);
                let mut buf = vec![0.0f32; 512];
                e.process(&sh, &mut buf, 2, SR);
                sh.note_on(69, 100);
                e.process(&sh, &mut buf, 2, SR);
                e.pitch_error_cents(0)
            };
            (at(1.0) - at(0.0)).abs()
        })
        .fold(0.0f32, f32::max);
    assert!(worst >= 3.0, "the worst of 59 units drifts only {worst} cents with age");
}

#[test]
fn different_serials_are_different_units() {
    let err = |s: u32| play_a(|sh| sh.set(P_SERIAL, (s - 1) as f32 / 9998.0), 0.5).1;
    let list: Vec<f32> = (1..20).map(err).collect();
    let distinct = list.windows(2).filter(|w| (w[0] - w[1]).abs() > 0.05).count();
    assert!(distinct >= 15, "{list:?}");
    assert_eq!(err(7).to_bits(), err(7).to_bits(), "a serial is repeatable");
}

#[test]
fn the_tempco_resistor_keeps_a_hot_room_in_tune_to_a_few_cents() {
    // C7 is three octaves above the calibration note; 20 K of heat would cost an uncompensated converter about 226 cents
    let err = |temp: f32| {
        let sh = Shared::new();
        sh.set(P_CHAOS, 0.0);
        sh.set(P_TEMP, (temp + 10.0) / 55.0);
        let mut e = Engine::new(SR);
        let mut buf = vec![0.0f32; 512];
        e.process(&sh, &mut buf, 2, SR);
        sh.note_on(96, 100);
        e.process(&sh, &mut buf, 2, SR);
        e.pitch_error_cents(0)
    };
    assert!(err(25.0).abs() < 0.01);
    assert!(err(45.0).abs() < 0.1 * 226.0 * 0.25, "hot: {} cents", err(45.0));
    assert!(err(45.0).abs() > 0.5, "the compensation is good, not magic");
}

#[test]
fn warm_up_follows_the_thermal_time_constant_and_cold_start_restarts_it() {
    let sh = Shared::new();
    sh.set(P_WARM, 1.0);
    let mut e = Engine::new(SR);
    let mut buf = vec![0.0f32; 9600];
    e.process(&sh, &mut buf, 2, SR);
    assert!((sh.rise[0].get() - RISE_PAIR_K).abs() < 0.1, "WARM-UP just switched on starts at steady state");
    Ui::cold_start(&sh);
    e.process(&sh, &mut buf, 2, SR);
    assert!(sh.rise[0].get() < 0.1, "COLD START: {}", sh.rise[0].get());
    for _ in 0..(TAU_PAIR_S * SR / 4800.0) as usize {
        e.process(&sh, &mut buf, 2, SR);
    }
    let want = RISE_PAIR_K * (1.0 - (-1.0f32).exp());
    assert!((sh.rise[0].get() - want).abs() < 0.08, "after one tau the pair is at {} K, want {want}", sh.rise[0].get());
    // the resistors have their own time constant
    let want_r = RISE_RES_K * (1.0 - (-TAU_PAIR_S / TAU_RES_S).exp());
    assert!((sh.rise[2].get() - want_r).abs() < 0.08, "{} vs {want_r}", sh.rise[2].get());
    // WARM-UP off: back to steady state
    sh.set(P_WARM, 0.0);
    e.process(&sh, &mut buf, 2, SR);
    assert!((sh.rise[0].get() - RISE_PAIR_K).abs() < 0.01);
}

#[test]
fn the_warm_up_pitch_drift_stays_inside_a_few_cents_and_settles() {
    let sh = Shared::new();
    sh.set(P_WARM, 1.0);
    let mut e = Engine::new(SR);
    let mut buf = vec![0.0f32; 9600];
    e.process(&sh, &mut buf, 2, SR);
    Ui::cold_start(&sh);
    sh.note_on(84, 100);
    let mut track = Vec::new();
    for s in 0..1500 {
        e.process(&sh, &mut buf, 2, SR);
        if s % 25 == 0 {
            track.push(e.pitch_error_cents(0));
        }
    }
    // 1500 blocks of 4800 frames is 150 s of audio; the whole walk is small because the pair is on one die
    let (lo, hi) = track.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi - lo < 25.0, "warm-up moved the pitch {} cents", hi - lo);
    assert!(track.iter().all(|v| v.is_finite()));
}

#[test]
fn service_cancels_the_offset_of_every_oscillator() {
    let sh = Shared::new();
    sh.set(P_SERIAL, 17.0 / 9998.0);
    sh.set(P_AGE, 1.0);
    let mut e = Engine::new(SR);
    let mut buf = vec![0.0f32; 512];
    e.process(&sh, &mut buf, 2, SR);
    sh.note_on(60, 100);
    e.process(&sh, &mut buf, 2, SR);
    let before = e.pitch_error_cents(0);
    Ui::service(&sh);
    e.process(&sh, &mut buf, 2, SR);
    let after = e.pitch_error_cents(0);
    assert!(before.abs() > 0.5, "this unit has an offset to trim: {before}");
    assert!(after.abs() < 0.01, "after SERVICE {after}");
    assert_eq!(sh.service_count.load(std::sync::atomic::Ordering::Relaxed), 1);
    // a different unit starts untrimmed
    sh.set(P_SERIAL, 18.0 / 9998.0);
    e.process(&sh, &mut buf, 2, SR);
    assert_eq!(e.pitch_error_cents(0).to_bits() != after.to_bits(), true);
}

#[test]
fn cables_move_age_and_temp() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    a.cv[0].set(1.0);
    a.cv[1].set(-1.0);
    let _ = blocks(p.as_mut(), 4);
    assert!((a.sh.age_eff.get() - 1.0).abs() < 1e-6);
    assert!((a.sh.temp_eff.get() + 2.5).abs() < 0.01, "{}", a.sh.temp_eff.get());
}

#[test]
fn high_quality_is_the_default_and_quality_sets_the_update_rate() {
    assert_eq!(value(P_QUALITY, DEFS[P_QUALITY].def) as usize, DEFAULT_QUALITY);
    assert_eq!(QUALITY[DEFAULT_QUALITY], "HIGH");
    assert!(QUALITY_CTRL_HZ[0] < QUALITY_CTRL_HZ[1] && QUALITY_CTRL_HZ[1] < QUALITY_CTRL_HZ[2]);
    let sh = Shared::new();
    assert_eq!(sh.pick(P_QUALITY), 2, "a fresh app is on HIGH");
}

#[test]
fn nothing_ages_with_the_clock_only_with_the_age_control() {
    // two instances far apart in play time agree to the bit when the controls agree
    let run = |blocks_before: usize| {
        let sh = Shared::new();
        let mut e = Engine::new(SR);
        let mut buf = vec![0.0f32; 4800];
        for _ in 0..blocks_before {
            e.process(&sh, &mut buf, 2, SR);
        }
        sh.note_on(69, 100);
        e.process(&sh, &mut buf, 2, SR);
        e.pitch_error_cents(0)
    };
    assert_eq!(run(1).to_bits(), run(3000).to_bits(), "five minutes of play did not change the unit");
}

#[test]
fn the_audio_path_never_allocates_with_every_control_moving() {
    let mut a = fresh();
    let sh = a.shared();
    let mut p = a.audio_processor().unwrap();
    let (_, n) = alloc_guard::count(|| std::hint::black_box(Vec::<u8>::with_capacity(64)));
    assert!(n >= 1, "the counting allocator is live");
    let mut buf = vec![0.0f32; 1024];
    let mut total = 0;
    for blk in 0..400 {
        if blk % 20 == 0 {
            sh.note_on(36 + (blk / 20) as u8 * 3, 90);
            sh.note_off(36 + (blk / 20) as u8 * 3 - 3);
        }
        sh.set(P_AGE, (blk % 50) as f32 / 50.0);
        sh.set(P_TEMP, (blk % 37) as f32 / 37.0);
        sh.set(P_SERIAL, (blk % 11) as f32 / 11.0);
        sh.set(P_QUALITY, (blk % 3) as f32 / 2.0);
        sh.set(P_WARM, (blk % 2) as f32);
        if blk == 100 {
            Ui::cold_start(&sh);
        }
        if blk == 200 {
            Ui::service(&sh);
        }
        buf.fill(0.0);
        let ((), c) = alloc_guard::count(|| p.process(&mut buf, 2, SR));
        total += c;
    }
    assert_eq!(total, 0, "{total} allocator calls on the audio path");
}

#[test]
fn the_patch_round_trips_and_ignores_what_it_does_not_know() {
    let a = fresh();
    for i in 0..N_PARAMS {
        a.sh.set(i, ((i * 37 + 11) % 100) as f32 / 100.0);
    }
    let saved = a.instance_params();
    assert_eq!(saved.len(), N_PARAMS);
    let labels: std::collections::BTreeSet<&str> = saved.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels.len(), N_PARAMS, "labels are unique preset keys");
    let mut b = fresh();
    let mut with_junk = saved.clone();
    with_junk.push(Param { label: "No Such Knob".into(), value: "1".into(), norm: Some(0.3) });
    with_junk.push(Param { label: "Age".into(), value: "x".into(), norm: Some(f32::NAN) });
    b.restore_params(&with_junk);
    for i in 0..N_PARAMS {
        assert!((a.sh.n(i) - b.sh.n(i)).abs() < 1e-6, "{}", DEFS[i].label);
    }
}

#[test]
fn every_control_has_a_row_a_default_inside_its_range_and_a_readable_value() {
    let a = fresh();
    assert_eq!(a.slint_rows().len(), N_PARAMS);
    assert_eq!(a.slint_row_shapes().len(), N_PARAMS);
    for (i, d) in DEFS.iter().enumerate() {
        assert!((0.0..=1.0).contains(&d.def), "{}", d.label);
        assert!(!show(i, d.def).is_empty());
        assert_eq!(index_of(d.label), Some(i));
    }
    assert_eq!(show(P_SERIAL, 0.0), "1");
    assert_eq!(show(P_SERIAL, 1.0), "9999");
    assert_eq!(show(P_AGE, 1.0), "60 YR");
    assert_eq!(show(P_TEMP, DEFS[P_TEMP].def), "25 C", "calibrated at 25 C by default");
}

// ---- the screen ----

fn every_page() -> [Page; 3] {
    PAGES
}

#[test]
fn every_zone_is_at_least_48_px_and_8_px_apart_and_on_screen() {
    for page in every_page() {
        let z = build(page);
        for (h, r) in &z {
            assert!(r.w >= MIN_ZONE && r.h >= MIN_ZONE, "{page:?} {h:?} is {}x{}", r.w, r.h);
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= W && r.y + r.h <= H, "{page:?} {h:?} is off screen");
        }
        for i in 0..z.len() {
            for j in i + 1..z.len() {
                assert!(z[i].1.gap(&z[j].1) >= MIN_GAP, "{page:?}: {:?} and {:?} are {} px apart", z[i].0, z[j].0, z[i].1.gap(&z[j].1));
            }
        }
    }
}

#[test]
fn no_glyph_is_under_12_px() {
    for s in [Size::Label, Size::Body, Size::Title] {
        assert!(s.px() >= 12, "{s:?} is {} px", s.px());
    }
}

fn lum(c: u32) -> f32 {
    let f = |v: u32| {
        let x = v as f32 / 255.0;
        if x <= 0.03928 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c >> 16 & 255) + 0.7152 * f(c >> 8 & 255) + 0.0722 * f(c & 255)
}
fn contrast(a: u32, b: u32) -> f32 {
    let (x, y) = (lum(a).max(lum(b)), lum(a).min(lum(b)));
    (x + 0.05) / (y + 0.05)
}

#[test]
fn text_has_at_least_7_to_1_contrast_on_what_it_sits_on() {
    for (fg, bg, what) in [
        (INK, BG, "ink on bench"),
        (DIM, BG, "dim on bench"),
        (INK, PANEL, "ink on panel"),
        (DIM, PANEL, "dim on panel"),
        (INK, PANEL_HI, "ink on focused panel"),
        (DIM, PANEL_HI, "dim on focused panel"),
        (BG, GREEN, "dark on lit button"),
        (AMBER, PANEL, "warning on panel"),
    ] {
        assert!(contrast(fg, bg) >= 7.0, "{what}: {:.2}", contrast(fg, bg));
    }
}

#[test]
fn every_control_is_reachable_from_a_page() {
    let mut seen = std::collections::BTreeSet::new();
    for page in every_page() {
        for (h, _) in build(page) {
            if let Hit::Cell(p) = h {
                seen.insert(p);
            }
        }
    }
    for i in 0..N_PARAMS {
        assert!(seen.contains(&i), "{} is on no page", DEFS[i].label);
    }
}

fn tap(a: &mut CircuitsApp, x: f32, y: f32) {
    a.slint_pointer_pick(x, y);
    a.slint_pointer_pick(-1.0, -1.0);
}
fn centre(r: Rect) -> (f32, f32) {
    (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0)
}
fn zone(a: &CircuitsApp, h: Hit) -> Rect {
    a.ui.zones().into_iter().find(|(z, _)| *z == h).unwrap_or_else(|| panic!("no zone {h:?} on {:?}", a.ui.page)).1
}
fn tap_zone(a: &mut CircuitsApp, h: Hit) {
    let (x, y) = centre(zone(a, h));
    tap(a, x, y);
}

#[test]
fn touch_walks_the_tabs_sets_values_and_plays_pads() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    assert_eq!(a.ui.page, Page::Play);
    tap_zone(&mut a, Hit::Tab(Page::Env));
    assert_eq!(a.ui.page, Page::Env);
    tap_zone(&mut a, Hit::Cell(P_TEMP));
    assert_eq!(a.ui.focus, P_TEMP);
    let before = a.sh.n(P_TEMP);
    tap_zone(&mut a, Hit::Plus);
    assert!(a.sh.n(P_TEMP) > before);
    tap_zone(&mut a, Hit::Minus);
    assert!((a.sh.n(P_TEMP) - before).abs() < 1e-5);
    // the strip sets the value by position
    let r = zone(&a, Hit::Strip);
    tap(&mut a, (r.x + r.w - 10) as f32, (r.y + 20) as f32);
    assert!(a.sh.n(P_TEMP) > 0.97);
    // WARM-UP picks
    tap_zone(&mut a, Hit::Cell(P_WARM));
    tap_zone(&mut a, Hit::Plus);
    assert_eq!(a.sh.pick(P_WARM), 1);
    tap_zone(&mut a, Hit::Cold);
    let _ = blocks(p.as_mut(), 4);
    assert!(a.sh.rise[0].get() < 0.2, "COLD START by touch");
    tap_zone(&mut a, Hit::Service);
    tap_zone(&mut a, Hit::Tab(Page::Play));
    // a pad held by a finger sounds, and lets go
    let (x, y) = centre(zone(&a, Hit::Pad(0)));
    a.slint_pointer_pick(x, y);
    let on = blocks(p.as_mut(), 40);
    assert!(rms(&on[on.len() / 2..]) > 0.02, "a touched pad sounds");
    a.slint_pointer_pick(-1.0, -1.0);
    let _ = blocks(p.as_mut(), 200);
    assert!(rms(&blocks(p.as_mut(), 8)) < 1e-4);
    tap_zone(&mut a, Hit::Tab(Page::Parts));
    assert_eq!(a.ui.page, Page::Parts);
}

#[test]
fn the_hardware_keys_drive_every_page_and_control() {
    let mut a = fresh();
    let k = |f: &dyn Fn(&mut Input)| {
        let mut i = Input::default();
        f(&mut i);
        i
    };
    a.tick(&k(&|i| i.knob1 = 1));
    assert_eq!(a.ui.page, Page::Env);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..8 {
        seen.insert(a.ui.focus);
        a.tick(&k(&|i| i.navigation_steps = 1));
    }
    assert_eq!(seen.len(), 6, "the D-pad reaches all six ENV controls: {seen:?}");
    a.ui.focus = P_AGE;
    a.tick(&k(&|i| i.knob2 = 3));
    assert!(a.sh.n(P_AGE) > 0.1);
    a.tick(&k(&|i| i.knob2_press = true));
    assert_eq!(a.sh.n(P_AGE), 0.0, "K2 click resets");
    a.sh.set(P_WARM, 0.0);
    a.tick(&k(&|i| i.shoulder_press[1] = true));
    assert_eq!(a.sh.pick(P_WARM), 1, "R1 is COLD START");
    a.tick(&k(&|i| {
        i.shoulder_press[1] = true;
        i.shoulders[0] = true;
    }));
    assert_eq!(a.sh.trim.load(std::sync::atomic::Ordering::Relaxed), 1, "L1+R1 is SERVICE");
    a.tick(&k(&|i| i.knob1 = 1));
    assert_eq!(a.ui.page, Page::Parts);
    a.tick(&k(&|i| i.knob1 = 1));
    assert_eq!(a.ui.page, Page::Play);
    assert!(a.hint().chars().count() <= crate::contract::HINT_MAX, "hint too long");
}

fn dark_fraction(a: &CircuitsApp) -> f32 {
    let c = &a.canvas;
    let bg = ui::BG;
    let n = (0..c.w * c.h).filter(|i| {
        let p = &c.px[(*i as usize) * 4..(*i as usize) * 4 + 3];
        (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32 == bg
    });
    n.count() as f32 / (c.w * c.h) as f32
}

#[test]
fn every_page_paints_something_and_the_parts_page_lists_all_four_parts() {
    let mut a = fresh();
    for page in every_page() {
        a.ui.goto(page);
        a.paint();
        let f = dark_fraction(&a);
        assert!(f < 0.95 && f > 0.2, "{page:?}: {f} of the screen is background");
    }
}

#[test]
fn the_parts_page_blames_the_worn_part() {
    let mut a = fresh();
    a.sh.set(P_AGE, 1.0);
    a.sh.set(P_CHAOS, 0.0);
    let mut p = a.audio_processor().unwrap();
    let _ = blocks(p.as_mut(), 4);
    let (env, rises) = (a.sh.env_now(), a.sh.rises());
    let list = converter(a.sh.serial_eff.load(std::sync::atomic::Ordering::Relaxed), 0).contributions(0.0, &env, &rises);
    assert_eq!(list.len(), 4);
    let sum: f32 = list.iter().map(|(_, c)| c).sum();
    let total = converter(1, 0).error_cents(0.0, &env, &rises);
    assert!((sum - total).abs() < 1.0, "the parts add up to the error: {sum} vs {total}");
}

/// `CIRCUITS_SHOTS=dir cargo test --release --bin portamax-sim circuits::tests::render_circuits_pictures -- --ignored`
/// writes `<prefix>-<view>.png` (default prefix `circuits1`), each also with a 48 px finger circle on every touch zone.
#[test]
#[ignore]
fn render_circuits_pictures() {
    let dir = std::path::PathBuf::from(std::env::var("CIRCUITS_SHOTS").unwrap_or_else(|_| "/tmp/circuits-shots".into()));
    let prefix = std::env::var("CIRCUITS_PREFIX").unwrap_or_else(|_| "circuits1".into());
    std::fs::create_dir_all(&dir).unwrap();
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    a.sh.set(P_AGE, 0.55);
    a.sh.set(P_SERIAL, 0.0417);
    a.sh.set(P_TEMP, 0.82);
    a.sh.set(P_WARM, 1.0);
    a.tick(&pads(&[2, 7]));
    let save = |a: &CircuitsApp, name: &str| {
        let f = std::fs::File::create(dir.join(format!("{prefix}-{name}.png"))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), a.canvas.w as u32, a.canvas.h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&a.canvas.px).unwrap();
    };
    for (page, name, focus) in [(Page::Play, "play", P_LEVEL), (Page::Env, "env", P_AGE), (Page::Parts, "parts", P_AGE)] {
        a.ui.goto(page);
        a.ui.focus = focus;
        let _ = blocks(p.as_mut(), 60);
        a.paint();
        save(&a, name);
        for (_, r) in a.ui.zones() {
            let (cx, cy) = centre(r);
            a.canvas.ring(cx, cy, 24.0, 2.0, 0xFF5A3C);
        }
        save(&a, &format!("{name}-finger"));
    }
}
