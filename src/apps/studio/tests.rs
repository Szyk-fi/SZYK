//! App-level tests: input mapping, the Mixer link, the views, the touch targets.

use super::*;
use crate::app::SlintExtra;

pub fn app() -> (StudioApp, Arc<AudioBus>, Arc<StudioLink>, Arc<NoteBus>) {
    let bus = Arc::new(AudioBus::new());
    let notes = Arc::new(NoteBus::new());
    let link = Arc::new(StudioLink::new());
    let a = StudioApp::new(Arc::new(Clock::new()), Arc::clone(&notes), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()), Arc::clone(&link));
    (a, bus, link, notes)
}

fn view(a: &mut StudioApp, v: View) {
    let (u, st) = a.ui_and_studio();
    u.set_view(st, v);
}

fn pad(i: usize) -> Input {
    let mut g = [false; 16];
    g[i] = true;
    Input { grid: g, ..Default::default() }
}

fn run(a: &mut StudioApp, p: &mut Box<dyn AudioProcessor>, blocks: usize) {
    let clock = Arc::clone(&a.studio().clock);
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..blocks {
        buf.iter_mut().for_each(|x| *x = 0.0);
        p.process(&mut buf, 2, 48_000.);
        assert!(buf.iter().all(|x| x.is_finite()));
        clock.end_block(512, 48_000.);
        a.tick(&Input::default());
    }
}

#[test]
fn the_app_builds_and_draws_every_view() {
    let (mut a, _, _, _) = app();
    for v in View::ALL {
        view(&mut a, v);
        let SlintExtra::Daw(d) = a.slint_extra() else { panic!("not a Daw frame") };
        assert!(d.cells.len() > 20, "{v:?} has {} cells", d.cells.len());
        assert!(d.cells.len() < 700, "{v:?} has {} cells", d.cells.len());
        assert!(!a.hint().is_empty());
    }
}

#[test]
fn every_hint_obeys_the_control_contract() {
    let (mut a, _, _, _) = app();
    for v in View::ALL {
        view(&mut a, v);
        assert!(crate::contract::hint_problems(&a.hint()).is_empty(), "{v:?}: {:?}", crate::contract::hint_problems(&a.hint()));
    }
    // The note editor and the audio editor each have their own line.
    a.studio_mut().sel = (0, 0);
    a.studio_mut().new_clip(0, 0);
    view(&mut a, View::Clip);
    assert!(crate::contract::hint_problems(&a.hint()).is_empty());
}

#[test]
fn every_touch_target_is_big_enough_in_every_view() {
    let (mut a, _, _, _) = app();
    a.studio_mut().new_clip(0, 0);
    for v in View::ALL {
        view(&mut a, v);
        a.frame();
        for h in a.ui_state().hot.iter() {
            let (w, hh) = (h.r.2, h.r.3);
            if matches!(h.a, A::Roll | A::Wave | A::Lane(_) | A::Ruler) {
                continue;
            }
            assert!(w >= 26.0 && hh >= 22.0 && w.max(hh) >= 34.0, "{v:?} {:?} is only {w}x{hh}", h.a);
        }
    }
}

#[test]
fn a_view_never_draws_outside_its_surface() {
    let (mut a, _, _, _) = app();
    a.studio_mut().new_clip(0, 0);
    for v in View::ALL {
        view(&mut a, v);
        let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
        for c in &d.cells {
            assert!(c.x >= -0.5 && c.y >= -0.5 && c.x + c.w <= VW + 0.5 && c.y + c.h <= VH + 0.5, "{v:?}: cell {:?} at {},{} {}x{} leaves the surface", c.text, c.x, c.y, c.w, c.h);
        }
    }
}

#[test]
fn r1_walks_the_views_and_l1_r1_walks_back() {
    let (mut a, _, _, _) = app();
    let next = Input { shoulder_press: [false, true], ..Default::default() };
    let back = Input { shoulder_press: [false, true], shoulders: [true, false], ..Default::default() };
    a.tick(&next);
    assert_eq!(a.ui_state().view, View::Clip);
    a.tick(&next);
    assert_eq!(a.ui_state().view, View::Mixer);
    a.tick(&back);
    assert_eq!(a.ui_state().view, View::Clip);
}

#[test]
fn the_pads_are_a_window_onto_the_clip_grid_and_the_dpad_moves_it() {
    let (mut a, _, _, _) = app();
    a.studio_mut().new_clip(1, 2);
    a.studio_mut().new_clip(5, 9);
    // Pad 9 = row 2, col 1 of the window at (0, 0): track 2, scene 3.
    a.tick(&pad(9));
    assert_eq!(a.studio().sel, (1, 2));
    // Move the cursor with the D-pad: down 7 scenes and right 4 tracks pages the window.
    a.tick(&Input::default());
    for _ in 0..7 {
        a.tick(&Input { navigation_steps: 1, ..Default::default() });
    }
    for _ in 0..4 {
        a.tick(&Input { nav_x: 1, ..Default::default() });
    }
    assert_eq!(a.studio().sel, (5, 9));
    assert_eq!(a.ui_state().win, (4, 8), "the pad window follows the cursor by whole pages");
    a.tick(&Input::default());
    a.tick(&pad(5));
    assert_eq!(a.studio().sel, (5, 9), "pad 5 of that window is track 6, scene 10");
    assert_eq!(a.studio().state(5, 9), engine::EMPTY, "the engine has not run yet; the launch is queued");
}

#[test]
fn f2_cycles_the_pad_layers_and_the_scene_layer_launches_scenes() {
    let (mut a, _, _, _) = app();
    assert_eq!(a.grid_mode_label(), Some("CLIPS"));
    a.toggle_grid_mode();
    assert_eq!(a.grid_mode_label(), Some("SCENES"));
    a.studio_mut().new_clip(0, 0);
    a.studio_mut().new_clip(1, 0);
    let mut p = a.audio_processor().unwrap();
    run(&mut a, &mut p, 2);
    a.tick(&pad(0));
    run(&mut a, &mut p, 600);
    assert_eq!(a.studio().state(0, 0), engine::PLAYING);
    assert_eq!(a.studio().state(1, 0), engine::PLAYING, "a scene pad launches the whole row");
    a.tick(&Input::default());
    a.tick(&pad(9));
    run(&mut a, &mut p, 4);
    assert!(matches!(a.studio().state(0, 0), engine::STOPPED | engine::STOP_QUEUED), "stop all stops the clips, got {}", a.studio().state(0, 0));
}

#[test]
fn the_play_layer_and_a_midi_keyboard_play_the_instrument_of_the_selected_note_track() {
    let (mut a, _, _, notes) = app();
    let slot = notes.declare_instrument("inst", "Inst").unwrap();
    a.studio_mut().step_instrument(0, 1);
    a.toggle_grid_mode();
    a.toggle_grid_mode();
    assert_eq!(a.grid_mode_label(), Some("PLAY"));
    a.tick(&pad(12));
    let mut view = crate::note_bus::NoteView::default();
    notes.inbox(slot).unwrap().poll(&mut view);
    assert!(view.keys.iter().any(|k| *k != 0), "a pad sounds a note in the chosen instrument");
    a.tick(&Input::default());
    notes.inbox(slot).unwrap().poll(&mut view);
    assert!(view.keys.iter().all(|k| *k == 0), "and lifting it releases the note");
    let mut keys = [0u8; 128];
    keys[67] = 90;
    a.tick(&Input { midi_keys: crate::app::MidiKeys(keys), ..Default::default() });
    notes.inbox(slot).unwrap().poll(&mut view);
    assert_ne!(view.keys[67], 0, "a MIDI key does too");
}

#[test]
fn the_mixer_arms_a_track_by_name_and_wakes_the_studio() {
    let (mut a, bus, link, _) = app();
    bus.register("Rings");
    link.toggle_arm("Rings");
    assert!(a.needs_background_audio(), "an armed app keeps the Studio running");
    a.tick(&Input::default());
    let tr = &a.studio().p.tracks[4];
    assert_eq!(tr.input.as_deref(), Some("Rings"), "it gets the first free audio track");
    assert!(tr.arm);
    link.toggle_arm("Rings");
    a.tick(&Input::default());
    assert!(!a.studio().p.tracks[4].arm, "disarmed from outside");
    assert_eq!(a.studio().p.tracks[4].input.as_deref(), Some("Rings"), "the track keeps its source");
    a.studio_mut().set_arm(4, true);
    assert!(link.is_armed("Rings"), "arming in the Studio lights the Mixer's button");
}

#[test]
fn recording_a_source_from_the_pads_makes_a_clip_through_the_real_processor() {
    let (mut a, bus, _link, _) = app();
    let src = bus.register("Rings");
    *src.lock().unwrap() = vec![0.3; 512];
    a.studio_mut().step_input(4, 1);
    a.studio_mut().set_arm(4, true);
    a.studio_mut().p.rec_bars = 1;
    let mut p = a.audio_processor().unwrap();
    run(&mut a, &mut p, 2);
    a.studio_mut().sel = (4, 0);
    a.studio_mut().tap_slot(4, 0);
    run(&mut a, &mut p, 700);
    assert!(a.studio().p.clip(4, 0).is_some_and(|c| !c.is_midi()), "a bar of the source became an audio clip");
    assert!(a.needs_background_audio(), "and it keeps playing in the background");
}

#[test]
fn l1_arrows_set_the_tempo_and_l1_select_resets_the_focused_mixer_control() {
    let (mut a, _, _, _) = app();
    let l1 = |extra: Input| Input { shoulders: [true, false], ..extra };
    a.tick(&l1(Input { nav_x: 5, ..Default::default() }));
    assert_eq!(a.studio().p.bpm, 125.0);
    view(&mut a, View::Mixer);
    a.tick(&Input { nav_x: 3, ..Default::default() });
    assert!(a.studio().p.tracks[0].vol > 0.95, "the D-pad turns the focused control");
    a.tick(&l1(Input { nav_select: true, ..Default::default() }));
    assert_eq!(a.studio().p.tracks[0].vol, 0.85, "L1 + SELECT puts it back");
}

#[test]
fn the_screen_never_runs_out_of_things_to_do_with_nothing_loaded() {
    // An empty project: every view builds, every pad and every button is harmless.
    let (mut a, _, _, _) = app();
    let mut p = a.audio_processor().unwrap();
    for v in View::ALL {
        view(&mut a, v);
        a.frame();
        let hots: Vec<_> = a.ui_state().hot.clone();
        for h in hots {
            if matches!(h.a, A::ExpMix | A::ExpStems | A::ExpClip | A::ExpMidi | A::FileSave | A::FileSaveNew | A::FileLoad | A::FileNew) {
                continue;
            }
            a.pointer(h.r.0 + h.r.2 / 2.0, h.r.1 + h.r.3 / 2.0);
            a.pointer(-1.0, -1.0);
            run(&mut a, &mut p, 2);
            a.frame();
        }
        for i in 0..16 {
            a.tick(&pad(i));
            a.tick(&Input::default());
        }
    }
}

#[test]
fn the_processor_publishes_the_master_on_the_bus_and_stays_in_the_buffer_it_is_given() {
    let (mut a, bus, _, _) = app();
    let mut p = a.audio_processor().unwrap();
    assert!(a.audio_processor().is_none(), "the engine is handed out once");
    let idx = bus.index_of("Studio").expect("the Studio's master is on the audio bus");
    let _ = idx;
    let mut buf = vec![0.0f32; 4096 * 2];
    p.process(&mut buf, 2, 48_000.);
    let mut big = vec![0.0f32; 9000 * 2];
    p.process(&mut big, 2, 48_000.);
    assert!(big.iter().all(|x| *x == 0.0), "silence in, silence out, even for a block bigger than the engine's");
}

#[test]
fn the_mixer_sees_the_studio_play_and_record() {
    let (mut a, bus, link, _) = app();
    let src = bus.register("Rings");
    *src.lock().unwrap() = vec![0.3; 512];
    let mut p = a.audio_processor().unwrap();
    run(&mut a, &mut p, 2);
    assert!(!link.playing() && !link.recording());
    a.studio_mut().step_input(4, 1);
    a.studio_mut().set_arm(4, true);
    a.studio_mut().tap_slot(4, 0);
    run(&mut a, &mut p, 4);
    assert!(link.playing(), "the transport light follows the clock");
    assert!(link.recording(), "and the record light follows a take that is waiting or running");
}
