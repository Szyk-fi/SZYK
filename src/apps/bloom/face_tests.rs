//! The face: every touch path (rows, pages, tiles, RUN, STOP ALL, the orbit), the hardware paths that reach it, the
//! greeting bell (silent at open, once on the first action, again from its row, ended by STOP), the picture and the
//! touch geometry. Nothing here was heard by ear; the asserts are on the rendered samples and the app's own state.

use super::face::*;
use super::ui::*;
use super::*;
use crate::apps::studio::tests::alloc_guard;
use crate::audio::AudioProcessor;

pub(crate) fn new_app() -> BloomApp {
    BloomApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
}

/// `n` blocks of 512 frames; the left channel of each.
pub(crate) fn blocks(p: &mut Box<dyn AudioProcessor>, n: usize) -> Vec<f32> {
    let mut all = Vec::with_capacity(n * 512);
    for _ in 0..n {
        let mut b = vec![0.0f32; 1024];
        p.process(&mut b, 2, 48_000.0);
        all.extend(b.chunks(2).map(|f| f[0]));
    }
    all
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// A tap on row `i` of the Rove screen, on its left or right half.
fn tap_row(app: &mut BloomApp, i: usize, right: bool) {
    let x = ROW_X as f32 + if right { ROW_W as f32 - 12.0 } else { 12.0 };
    app.face_pointer(x, (ROW_Y + i as i32 * ROW_H) as f32 + 20.0);
}
fn tap(app: &mut BloomApp, h: HitId) {
    let hit = hits().into_iter().find(|x| x.id == h).unwrap();
    app.face_pointer(hit.x + hit.w / 2.0, hit.y + hit.h / 2.0);
}
fn press(i: Input) -> Input {
    i
}

// ------------------------------------------------------------------------------------------------ the bell

#[test]
fn it_opens_silent_and_the_first_touch_rings_the_bell_once() {
    let mut app = new_app();
    let mut p = app.audio_processor().unwrap();
    app.on_enter();
    for _ in 0..120 {
        app.tick(&Input::default());
    }
    let quiet = blocks(&mut p, 120);
    assert!(peak(&quiet) < 0.01, "silent at open ({})", peak(&quiet));
    assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 0, "nothing asked for the bell yet");

    tap(&mut app, HitId::Tile(2));
    assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 1, "the first touch asks for the bell");
    let x = blocks(&mut p, 200);
    assert!(peak(&x) > 0.05 && peak(&x) < 0.25, "the bell rings ({})", peak(&x));
    assert!(rms(&x[..48_000]) > 0.03, "and it is a bell, not a click");

    // further touches and keys do not ring it again
    tap(&mut app, HitId::Tile(3));
    tap_row(&mut app, 1, true);
    app.tick(&Input { knob1: 1, ..Default::default() });
    assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 1, "once per opening");

    // leaving and opening again re-arms it
    app.on_exit();
    app.on_enter();
    app.tick(&Input::default());
    assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 1, "an idle frame is not an action");
    app.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
    assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 2, "the next opening rings again on its first action");
}

#[test]
fn every_kind_of_first_action_greets() {
    let actions: Vec<(&str, Input)> = vec![
        ("pad", Input { grid: std::array::from_fn(|i| i == 5), ..Default::default() }),
        ("dial 1", Input { knob1: 1, ..Default::default() }),
        ("dial 2", Input { knob2: -1, ..Default::default() }),
        ("D-pad up", Input { navigation_steps: 1, ..Default::default() }),
        ("D-pad right", Input { nav_x: 1, ..Default::default() }),
        ("SELECT", Input { nav_select: true, ..Default::default() }),
        ("R1", Input { shoulder_press: [false, true], ..Default::default() }),
        ("dial press", Input { knob1_press: true, ..Default::default() }),
        ("stick", Input { stick: [0.8, 0.0], ..Default::default() }),
    ];
    for (name, i) in actions {
        let mut app = new_app();
        app.on_enter();
        app.tick(&press(i));
        assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 1, "{name} greets");
    }
    // a MIDI key too
    let mut app = new_app();
    let mut i = Input::default();
    i.midi_keys.0[60] = 90;
    app.tick(&i);
    assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 1, "a MIDI key greets");
}

#[test]
fn the_bell_row_rings_it_again_and_it_is_in_the_key_of_the_shape() {
    let mut app = new_app();
    let mut p = app.audio_processor().unwrap();
    app.face.page = 2;
    let rows = app.face_rows();
    let at = rows.iter().position(|r| *r == FaceRow::Bell).expect("the VOICE page has the bell");
    app.params.shapes[0].root.store(7, Ordering::Relaxed); // G
    tap_row(&mut app, at, true);
    assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 1);
    assert_eq!(app.params.bell_note.load(Ordering::Relaxed) % 12, 7, "the prime is G");
    assert!(peak(&blocks(&mut p, 100)) > 0.05);
    tap_row(&mut app, at, false);
    assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 2, "a tap on either half of the row rings it, on the first tap");
}

#[test]
fn stop_all_and_stop_sound_end_the_bell() {
    for how in 0..2 {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.ring_bell();
        assert!(peak(&blocks(&mut p, 60)) > 0.05);
        if how == 0 {
            tap(&mut app, HitId::StopAll);
        } else {
            app.silence();
        }
        let x = blocks(&mut p, 4);
        assert!(peak(&x) < 0.01, "the bell is gone at once ({how}): {}", peak(&x));
        assert!(peak(&blocks(&mut p, 100)) < 0.01);
    }
}

#[test]
fn the_bell_is_as_loud_as_anemones_own_voice() {
    // Anemone's own default shape running, measured the same way as the bell: peak, and RMS over seconds
    let mut app = new_app();
    app.params.shapes[0].running.store(true, Ordering::Relaxed);
    let mut p = app.audio_processor().unwrap();
    let own = blocks(&mut p, 94 * 12);
    let own_peak = peak(&own[48_000..]);
    let own_rms = rms(&own[48_000..]);
    let mut app = new_app();
    let mut p = app.audio_processor().unwrap();
    app.ring_bell();
    let bell = blocks(&mut p, 94 * 12);
    let (bell_peak, bell_rms) = (peak(&bell), rms(&bell[..48_000 * 4]));
    eprintln!("LOUDNESS own peak {own_peak:.3} rms {own_rms:.4}; bell peak {bell_peak:.3} rms(4 s) {bell_rms:.4}");
    assert!(own_peak > 0.02, "the shape sounds ({own_peak})");
    assert!(bell_peak > own_peak * 0.5 && bell_peak < own_peak * 2.0, "peak: bell {bell_peak}, own voice {own_peak}");
    assert!(bell_rms > own_rms * 0.4 && bell_rms < own_rms * 2.5, "rms: bell {bell_rms}, own voice {own_rms}");
}

#[test]
fn the_bell_adds_no_allocation_to_the_audio_thread() {
    // Anemone's own shape code already makes a few small allocations per block (its scale tables); this
    // test pins that the bell and its ring/kill signals add none to them: same count with and without.
    fn count_with(bell: bool) -> usize {
        let mut app = new_app();
        app.params.shapes[0].running.store(true, Ordering::Relaxed);
        app.params.shapes[3].running.store(true, Ordering::Relaxed);
        let mut p = app.audio_processor().unwrap();
        let _ = blocks(&mut p, 8);
        let mut b = vec![0.0f32; 1024];
        let ((), n) = alloc_guard::count(|| {
            for k in 0..300 {
                if bell && (k == 20 || k == 150) {
                    app.params.bell_ring.fetch_add(1, Ordering::Relaxed);
                }
                if bell && k == 250 {
                    app.params.bell_kill.fetch_add(1, Ordering::Relaxed);
                }
                b.fill(0.0);
                p.process(&mut b, 2, 48_000.0);
            }
        });
        n
    }
    let (without, with) = (count_with(false), count_with(true));
    assert_eq!(with, without, "the bell added {} allocator calls", with as i64 - without as i64);
}

#[test]
fn the_bell_goes_to_the_audio_bus_and_is_not_divided_by_the_voices() {
    let mut app = new_app();
    let mut p = app.audio_processor().unwrap();
    app.ring_bell();
    let alone = blocks(&mut p, 40);
    let mut app = new_app();
    for s in 0..NUM_SHAPES {
        app.params.shapes[s].running.store(true, Ordering::Relaxed);
    }
    let mut q = app.audio_processor().unwrap();
    app.ring_bell();
    let with_all = blocks(&mut q, 40);
    assert!(peak(&alone) > 0.05);
    assert!(rms(&with_all) > rms(&alone) * 0.7, "the bell stays whole beside eight shapes");
    assert!(!app.params.bus_out.lock().unwrap().is_empty(), "and it is on the app's bus output");
}

// ------------------------------------------------------------------------------------------------ rows and pages

#[test]
fn every_page_is_at_most_eight_rows_ends_with_page_and_says_what_each_row_is() {
    let mut app = new_app();
    for page in 0..PAGES {
        app.face.page = page;
        let rows = app.face_rows();
        assert!(rows.len() >= 4 && rows.len() <= 8, "page {page} has {} rows", rows.len());
        assert_eq!(*rows.last().unwrap(), FaceRow::Page, "page {page} ends with PAGE");
        assert_eq!(rows.iter().filter(|r| **r == FaceRow::Page).count(), 1);
        let t = app.face_texts();
        assert_eq!(t.len(), rows.len());
        for (r, row) in t.iter().zip(rows.iter()) {
            assert!(!r.label.is_empty(), "{row:?} has a label");
            assert!(!r.value.is_empty(), "{row:?} has a value");
            assert!(r.label.chars().count() <= 16 && r.value.chars().count() <= 24, "{} / {} fit the row", r.label, r.value);
            if let Some(f) = r.frac {
                assert!((0.0..=1.0).contains(&f), "{}: {f}", r.label);
            }
            let all = format!("{} {}", r.label, r.value).to_lowercase();
            assert!(!all.contains("knob"), "{all}");
        }
    }
}

#[test]
fn a_row_picks_on_the_first_tap_and_steps_on_its_halves() {
    // every row of every page, for an internal voice and for a shape that plays another instrument
    let mut app = new_app();
    for page in 0..PAGES {
        app.face.page = page;
        let n = app.face_rows().len();
        for i in 0..n {
            let row = app.face_rows()[i];
            if matches!(row, FaceRow::Page | FaceRow::Bell | FaceRow::Sel(Selection::Randomize(_) | Selection::Retrigger(_) | Selection::ShapePlays(_) | Selection::GateSource(_))) {
                continue; // the action rows have their own tests; PLAYS and GATE need a note bus / audio sources
            }
            let first = app.face_value(row);
            let frac = app.face_frac(row);
            app.face.row = (i + 1) % n;
            tap_row(&mut app, i, true);
            assert_eq!(app.face.row, i, "{row:?}: the first tap only picks the row");
            assert_eq!(app.face_value(row), first, "{row:?}: and changes nothing");
            tap_row(&mut app, i, true);
            let up = app.face_value(row);
            let up_frac = app.face_frac(row);
            tap_row(&mut app, i, false);
            tap_row(&mut app, i, false);
            let down = app.face_value(row);
            assert!(up != first || down != first, "{row:?} ({}): a tap on either half changes it ({first} / {up} / {down})", app.face_label(row));
            if let (Some(a), Some(b)) = (frac, up_frac) {
                assert!(b >= a - 1e-4 || down != first, "{row:?}: the right half raises the bar ({a} -> {b})");
            }
        }
    }
}

#[test]
fn the_right_half_raises_and_the_left_lowers_for_the_numbers() {
    let mut app = new_app();
    let at = |app: &BloomApp, page: usize, sel: Selection| {
        let _ = page;
        app.face_rows().iter().position(|r| *r == FaceRow::Sel(sel)).unwrap()
    };
    // RHYTHM: dots, triggers, probability, tempo
    let s = app.focus_shape();
    for (sel, get) in [
        (Selection::Dots(s), Box::new(|a: &BloomApp| a.params.shapes[0].dots.load(Ordering::Relaxed) as f32) as Box<dyn Fn(&BloomApp) -> f32>),
        (Selection::OuterDots(s), Box::new(|a: &BloomApp| a.params.shapes[0].outer.load(Ordering::Relaxed) as f32)),
        (Selection::Probability(s), Box::new(|a: &BloomApp| a.params.shapes[0].probability.get())),
        (Selection::MasterBpm, Box::new(|a: &BloomApp| a.params.master_bpm.get())),
        (Selection::Speed(s), Box::new(|a: &BloomApp| a.params.shapes[0].speed_hz.get())),
    ] {
        app.face.page = 0;
        let i = at(&app, 0, sel);
        tap_row(&mut app, i, true); // pick
        let v0 = get(&app);
        tap_row(&mut app, i, true);
        let up = get(&app);
        tap_row(&mut app, i, false);
        tap_row(&mut app, i, false);
        let down = get(&app);
        assert!(up > v0 && down < v0, "{sel:?}: {down} < {v0} < {up}");
    }
    // NOTES: octaves and lowest note move the ranges, scale moves the choice
    app.face.page = 1;
    let i = at(&app, 1, Selection::OctaveRange(s));
    tap_row(&mut app, i, true);
    tap_row(&mut app, i, true);
    assert_eq!(app.params.shapes[0].octave_range.load(Ordering::Relaxed), 4);
    tap_row(&mut app, i, false);
    assert_eq!(app.params.shapes[0].octave_range.load(Ordering::Relaxed), 3);
    let i = at(&app, 1, Selection::Scale(s));
    let scale = app.params.shapes[0].scale.load(Ordering::Relaxed);
    tap_row(&mut app, i, true);
    tap_row(&mut app, i, true);
    assert_eq!(app.params.shapes[0].scale.load(Ordering::Relaxed), scale + 1);
    let i = at(&app, 1, Selection::Root(s));
    tap_row(&mut app, i, true);
    tap_row(&mut app, i, true);
    assert_eq!(app.params.shapes[0].root.load(Ordering::Relaxed), 1);
}

#[test]
fn run_is_a_row_a_button_and_the_orbit() {
    let mut app = new_app();
    let run = |a: &BloomApp, s: usize| a.params.shapes[s].running.load(Ordering::Relaxed);
    assert!(!run(&app, 0), "every shape starts stopped");
    // the RUN row: right half starts, left half stops
    let i = app.face_rows().iter().position(|r| *r == FaceRow::Sel(Selection::Running(0))).unwrap();
    tap_row(&mut app, i, true);
    tap_row(&mut app, i, true);
    assert!(run(&app, 0));
    tap_row(&mut app, i, false);
    assert!(!run(&app, 0));
    // the button and the orbit toggle
    tap(&mut app, HitId::Run);
    assert!(run(&app, 0));
    tap(&mut app, HitId::Orbit);
    assert!(!run(&app, 0));
    tap(&mut app, HitId::Orbit);
    assert!(run(&app, 0));
    // another shape's tile, then RUN: that shape, not the first
    tap(&mut app, HitId::Tile(4));
    tap(&mut app, HitId::Run);
    assert!(run(&app, 4) && run(&app, 0));
    // STOP ALL stops every one
    tap(&mut app, HitId::StopAll);
    assert!((0..NUM_SHAPES).all(|s| !run(&app, s)));
}

#[test]
fn the_tiles_pick_all_eight_shapes_and_the_rows_follow_the_shape() {
    let mut app = new_app();
    for s in 0..NUM_SHAPES {
        tap(&mut app, HitId::Tile(s));
        assert_eq!(app.focus_shape(), s, "tile {}", s + 1);
        assert_eq!(app.bloom_visual().shape_index, s);
        let rows = app.face_rows();
        assert!(matches!(rows[0], FaceRow::Sel(Selection::Running(x)) if x == s), "the rows are shape {}'s", s + 1);
    }
    // a value set on one shape stays on it
    tap(&mut app, HitId::Tile(1));
    let i = app.face_rows().iter().position(|r| matches!(r, FaceRow::Sel(Selection::Dots(_)))).unwrap();
    tap_row(&mut app, i, true);
    tap_row(&mut app, i, true);
    assert_eq!(app.params.shapes[1].dots.load(Ordering::Relaxed), DEFAULT_DOTS + 1);
    assert_eq!(app.params.shapes[0].dots.load(Ordering::Relaxed), DEFAULT_DOTS);
}

#[test]
fn the_page_row_turns_through_the_four_pages_both_ways_and_back_to_the_first() {
    let mut app = new_app();
    for want in [1usize, 2, 3, 0] {
        let last = app.face_rows().len() - 1;
        tap_row(&mut app, last, true);
        assert_eq!(app.face.page, want);
        assert_eq!(app.face.row, 0, "a new page starts at its first row");
    }
    let last = app.face_rows().len() - 1;
    tap_row(&mut app, last, false);
    assert_eq!(app.face.page, 3, "the left half goes back (and wraps)");
    assert_eq!(app.face_label(*app.face_rows().last().unwrap()), "SHAPE PAGE");
    assert_eq!(app.face_value(*app.face_rows().last().unwrap()), "NEXT: RHYTHM");
}

#[test]
fn randomize_and_restart_act_on_the_first_tap() {
    let mut app = new_app();
    app.face.page = 3;
    let rows = app.face_rows();
    let rand = rows.iter().position(|r| matches!(r, FaceRow::Sel(Selection::Randomize(_)))).unwrap();
    let restart = rows.iter().position(|r| matches!(r, FaceRow::Sel(Selection::Retrigger(_)))).unwrap();
    let before = (app.params.shapes[0].dots.load(Ordering::Relaxed), app.params.shapes[0].scale.load(Ordering::Relaxed), app.params.shapes[0].speed_hz.get());
    tap_row(&mut app, rand, true);
    let after = (app.params.shapes[0].dots.load(Ordering::Relaxed), app.params.shapes[0].scale.load(Ordering::Relaxed), app.params.shapes[0].speed_hz.get());
    assert_ne!(before, after, "one tap randomizes the shape");
    assert!(app.params.shapes[0].random_start.load(Ordering::Relaxed));
    assert!(!app.params.shapes[0].running.load(Ordering::Relaxed), "and does not start it");
    app.params.shapes[0].random_start.store(false, Ordering::Relaxed);
    app.params.shapes[0].dot_phases[0].set(0.4);
    app.params.shapes[0].last_fired_dot.store(2, Ordering::Relaxed);
    tap_row(&mut app, restart, false);
    assert_eq!(app.params.shapes[0].last_fired_dot.load(Ordering::Relaxed), usize::MAX);
    assert_eq!(app.params.shapes[0].dot_phases[0].get(), 0.0, "one tap restarts the orbit");
}

#[test]
fn the_voice_page_follows_where_the_shape_plays() {
    let mut app = new_app();
    app.face.page = 2;
    let internal: Vec<String> = app.face_texts().iter().map(|t| t.label.clone()).collect();
    for l in ["PLAYS", "VOICE", "HARMONICS", "TIMBRE", "DECAY", "GATE AUDIO", "TEMPLE BELL"] {
        assert!(internal.iter().any(|x| x == l), "{l} on the VOICE page: {internal:?}");
    }
    // the PLAYS row steps where the notes go (internal, then the instruments on the note bus, or nowhere)
    let i = app.face_rows().iter().position(|r| matches!(r, FaceRow::Sel(Selection::ShapePlays(_)))).unwrap();
    let was = app.face_value(app.face_rows()[i]);
    tap_row(&mut app, i, true);
    tap_row(&mut app, i, true);
    assert!(app.face_texts().len() <= 8);
    let _ = was;
}

// ------------------------------------------------------------------------------------------------ geometry and picture

#[test]
fn every_touch_target_is_48_px_each_way_inside_the_screen_and_none_overlap() {
    let hs = hits();
    assert_eq!(hs.len(), 8 + 8 + 2 + 1);
    for h in &hs {
        assert!(h.w >= 48.0 && h.h >= 48.0, "{:?} is {} x {}", h.id, h.w, h.h);
        assert!(h.x >= 0.0 && h.y >= 0.0 && h.x + h.w <= W as f32 && h.y + h.h <= H as f32, "{:?} is on the screen", h.id);
    }
    for (a, b) in hs.iter().enumerate().flat_map(|(i, a)| hs[i + 1..].iter().map(move |b| (a, b))) {
        let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
        assert!(apart, "{:?} and {:?} overlap", a.id, b.id);
    }
}

#[test]
fn no_text_is_under_14_px_and_nothing_says_knob() {
    let src = include_str!("ui.rs");
    assert!(!src.contains("Fnt::S"), "the 6 x 12 font is under 14 px");
    let all = [include_str!("ui.rs"), include_str!("face.rs"), include_str!("snap.rs")];
    for s in all {
        for line in s.lines().filter(|l| l.contains('"') && !l.trim_start().starts_with("//")) {
            assert!(!line.to_lowercase().contains("knob"), "{line}");
        }
    }
}

fn px(extra: &crate::app::ScreenExtra, x: usize, y: usize) -> [u8; 3] {
    let i = (y * extra.width as usize + x) * 4;
    [extra.frame_rgba[i], extra.frame_rgba[i + 1], extra.frame_rgba[i + 2]]
}

fn screen(app: &mut BloomApp) -> crate::app::ScreenExtra {
    match app.slint_extra() {
        crate::app::SlintExtra::Screen(s) => s,
        _ => panic!("the play view is a screen"),
    }
}

#[test]
fn the_picture_is_720_by_432_on_black_with_soft_glows_and_no_gradient_fill() {
    let mut app = new_app();
    let s = screen(&mut app);
    assert_eq!((s.width, s.height), (720, 432));
    assert_eq!(s.frame_rgba.len(), 720 * 432 * 4);
    assert_eq!(px(&s, 2, 2), [0, 0, 0], "black background");
    assert_eq!(px(&s, 700, 428), [0, 0, 0]);
    assert_eq!(px(&s, 322, 200), [0, 0, 0], "the gap between the orbit and the rows is black");
    // the glow around a dot falls off smoothly: along a row from a trigger dot outwards no step is over 40 levels
    app.params.shapes[0].running.store(true, Ordering::Relaxed);
    let v = app.bloom_visual();
    let (ox, oy, _, _) = v.outer.iter().copied().find(|o| o.2).unwrap();
    let side = ORBIT.2 as f32;
    let (cx, cy, r) = (ORBIT.0 as f32 + side / 2.0, ORBIT.1 as f32 + side / 2.0, side * 0.45);
    let s = screen(&mut app);
    let (dx, dy) = (ox, oy);
    let mut prev = None;
    for k in 0..40 {
        let (x, y) = (cx + dx * (r + k as f32 * 0.6), cy + dy * (r + k as f32 * 0.6));
        let p = px(&s, x as usize, y as usize);
        let lum = p[0] as i32 + p[1] as i32 + p[2] as i32;
        if let Some(q) = prev {
            assert!((lum - q as i32).abs() < 200, "a hard edge at step {k}: {q} -> {lum}");
        }
        prev = Some(lum);
    }
}

#[test]
fn the_picture_changes_with_the_shape_the_page_the_flares_and_the_bell() {
    let mut app = new_app();
    app.params.shapes[0].running.store(true, Ordering::Relaxed);
    let a = screen(&mut app).frame_rgba;
    app.face.page = 1;
    let b = screen(&mut app).frame_rgba;
    assert_ne!(a, b, "another page is another picture");
    app.face.page = 0;
    app.set_focus_shape(3);
    let c = screen(&mut app).frame_rgba;
    assert_ne!(a, c, "another shape");
    app.set_focus_shape(0);
    let before = screen(&mut app).frame_rgba;
    app.face.flash_outer[0] = 1.0;
    app.face.flash_dot[2] = 1.0;
    let flare = screen(&mut app).frame_rgba;
    assert_ne!(before, flare, "a note that fires flares");
    app.face.flash_outer[0] = 0.0;
    app.face.flash_dot[2] = 0.0;
    app.ring_bell();
    app.face.bell_age = 1.0;
    let ring = screen(&mut app).frame_rgba;
    assert_ne!(before, ring, "the bell sends a slow ring out");
    app.face.bell_age = 20.0;
    assert_eq!(screen(&mut app).frame_rgba, before, "and it is gone again");
}

#[test]
fn a_firing_dot_raises_the_counter_and_flares_the_picture() {
    let mut app = new_app();
    app.params.shapes[0].running.store(true, Ordering::Relaxed);
    let mut p = app.audio_processor().unwrap();
    let mut flared = false;
    for _ in 0..40 {
        let _ = blocks(&mut p, 94);
        app.tick(&Input::default());
        if app.face.flash_outer.iter().any(|f| *f > 0.5) || app.face.flash_dot.iter().any(|f| *f > 0.5) {
            flared = true;
            break;
        }
    }
    assert!(app.params.shapes[0].fires.load(Ordering::Relaxed) > 0, "the audio thread counted a note");
    assert!(flared, "and the screen flared it");
    // the flare fades in about FLASH_SECS
    for _ in 0..60 {
        app.tick(&Input::default());
    }
    assert!(app.face.flash_outer.iter().chain(app.face.flash_dot.iter()).all(|f| *f < 0.2), "the flare has faded");
}

#[test]
fn taps_off_the_targets_and_in_the_menu_do_nothing_but_greet() {
    let mut app = new_app();
    let before = (app.face.page, app.face.row, app.focus_shape());
    app.face_pointer(-1.0, -1.0);
    app.face_pointer(322.0, 200.0); // the gap between the orbit and the rows
    app.face_pointer(719.0, 431.0);
    assert_eq!((app.face.page, app.face.row, app.focus_shape()), before);
    assert_eq!(app.params.bell_ring.load(Ordering::Relaxed), 1, "a touch off a target is still the first touch");
    // R1 opens the full menu: the picture steps aside for the list, and taps do not act on the hidden face
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert!(matches!(app.slint_extra(), crate::app::SlintExtra::None), "the menu is the list");
    tap(&mut app, HitId::StopAll);
    tap(&mut app, HitId::Tile(5));
    assert_eq!(app.focus_shape(), before.2);
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert!(matches!(app.slint_extra(), crate::app::SlintExtra::Screen(_)), "R1 again is the picture");
}

#[test]
fn the_hardware_play_view_still_works_beside_the_face() {
    let mut app = new_app();
    let speed = app.params.shapes[0].speed_hz.get();
    app.tick(&Input { knob1: 3, ..Default::default() });
    assert!(app.params.shapes[0].speed_hz.get() > speed, "dial 1 is the shape's speed");
    app.tick(&Input { navigation_steps: -1, ..Default::default() });
    assert_eq!(app.params.shapes[0].pattern.load(Ordering::Relaxed), 1, "D-pad up is the next pattern");
    // and the face shows it
    app.face.page = 0;
    let pat = app.face_rows().iter().position(|r| matches!(r, FaceRow::Sel(Selection::Pattern(_)))).unwrap();
    assert_eq!(app.face_texts()[pat].value, PATTERN_NAMES[1].to_uppercase().chars().take(24).collect::<String>());
    // the dials line names what the play view is turning
    let line = app.face_dials();
    assert!(!line.is_empty() && !line.to_lowercase().contains("knob"), "{line}");
    // the SHAPE action
    let s = app.focus_shape();
    app.rove_action();
    assert_eq!(app.focus_shape(), (s + 1) % NUM_SHAPES);
}

#[test]
fn the_hint_says_what_to_do_and_a_status_replaces_it_for_a_while() {
    let mut app = new_app();
    assert!(app.face_hint().contains("START"), "{}", app.face_hint());
    app.params.shapes[0].running.store(true, Ordering::Relaxed);
    assert!(app.face_hint().contains("ROW"));
    tap(&mut app, HitId::StopAll);
    assert_eq!(app.face_hint(), "ALL STOPPED");
    for _ in 0..200 {
        app.tick(&Input::default());
    }
    assert!(app.face_hint().contains("START"), "the status clears: {}", app.face_hint());
    assert!(app.face_hint().chars().count() <= 47, "it fits the line");
}
