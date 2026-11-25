//! App-level tests: input mapping, the Mixer link, the views, the touch targets.

use super::*;
use crate::app::SlintExtra;

pub fn app() -> (StudioApp, Arc<AudioBus>, Arc<StudioLink>, Arc<NoteBus>) {
    let bus = Arc::new(AudioBus::new());
    let notes = Arc::new(NoteBus::new());
    let link = Arc::new(StudioLink::new());
    let mut a = StudioApp::new(Arc::new(Clock::new()), Arc::clone(&notes), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()), Arc::clone(&link));
    a.wide.on = false;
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
    // (The FILE pads save, so they write to a scratch card, never to the real `sd/`.)
    let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let scratch = std::env::temp_dir().join(format!("portamax-studio-pads-{}", std::process::id()));
    std::env::set_var("PORTAMAX_SD_DIR", &scratch);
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
    std::env::remove_var("PORTAMAX_SD_DIR");
    let _ = std::fs::remove_dir_all(&scratch);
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

// ---------------------------------------------------------------------------
// Real-time rule: the audio path never allocates or frees. A counting global
// allocator (this test binary only) counts the calls made on the calling
// thread while a guard is armed; the tests arm it around `process` only.

pub(crate) mod alloc_guard {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    thread_local! {
        static ARMED: Cell<bool> = const { Cell::new(false) };
        static CALLS: Cell<usize> = const { Cell::new(0) };
        /// Debugging aid: print the backtrace of the next N allocator calls while armed (`PORTAMAX_ALLOC_TRACE=N`).
        static TRACE_LEFT: Cell<usize> = const { Cell::new(0) };
    }

    pub fn trace_next(n: usize) {
        TRACE_LEFT.with(|t| t.set(n));
    }

    pub struct Counting;

    fn note() {
        // `try_with` so a call during thread teardown cannot panic inside the allocator.
        let _ = ARMED.try_with(|a| {
            if a.get() {
                let _ = CALLS.try_with(|c| c.set(c.get() + 1));
                if TRACE_LEFT.try_with(|t| { let n = t.get(); t.set(n.saturating_sub(1)); n > 0 }).unwrap_or(false) {
                    a.set(false);
                    {
                        let bt = std::backtrace::Backtrace::force_capture().to_string();
                        let short: Vec<&str> = bt.lines().filter(|l| l.trim_start().starts_with("at ") && (l.contains("./src/") || l.contains("portamax-sim/src/")) && !l.contains("rt_audit") && !l.contains("studio/tests.rs") && !l.contains("app_runtime")).take(4).map(|l| l.trim()).collect();
                        eprintln!("ALLOC TRACE: {}", short.join("  <-  "));
                    }
                    a.set(true);
                }
            }
        });
    }

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            note();
            System.alloc(l)
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            note();
            System.alloc_zeroed(l)
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            note();
            System.dealloc(p, l)
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            note();
            System.realloc(p, l, n)
        }
    }

    #[global_allocator]
    static COUNTING: Counting = Counting;

    /// Runs `f` and returns how many allocator calls (alloc, free, realloc) it made on this thread.
    pub fn count<R>(f: impl FnOnce() -> R) -> (R, usize) {
        CALLS.with(|c| c.set(0));
        ARMED.with(|a| a.set(true));
        let r = f();
        ARMED.with(|a| a.set(false));
        (r, CALLS.with(|c| c.get()))
    }
}

#[test]
fn the_audio_path_never_allocates_or_frees_while_playing_recording_launching_and_automating() {
    // The guard itself works: a deliberate allocation is counted.
    let (_, n) = alloc_guard::count(|| std::hint::black_box(Vec::<u8>::with_capacity(64)));
    assert!(n >= 1, "the counting allocator is live");
    let (mut a, bus, _link, notes) = app();
    let src = bus.register("Rings");
    *src.lock().unwrap() = vec![0.3; 512];
    let mut keys = notes.register_source("Keys");
    let _inst = notes.declare_instrument("inst", "Inst").unwrap();
    {
        let st = a.studio_mut();
        st.p.rec_bars = 1;
        st.step_instrument(0, 1); // T1 plays the instrument
        st.new_clip(0, 0);
        st.edit_clip(0, 0, |c| c.as_midi_mut().map(|m| m.toggle(0.0, 60, 1.0, 100) && m.toggle(1.0, 64, 1.0, 100)).is_some());
        st.p.tracks[3].rec_from = Some("Keys".into()); // T4 records notes from Keys
        st.sync_inputs(3);
        st.set_arm(3, true);
        st.step_input(4, 1); // T5, T6 record Rings
        st.step_input(5, 1);
        st.set_arm(4, true);
        st.p.tracks[4].monitor = true;
        st.set_arm(5, true);
        st.sync_tracks();
        st.toggle_metronome();
        st.toggle_count_in();
    }
    let mut p = a.audio_processor().unwrap();
    let mut total = 0usize;
    let mut worst = String::new();
    let mut buf = vec![0.0f32; 1024];
    // One block: UI work (pump, drains, drops) is outside the guard, `process` inside it.
    let mut block = |a: &mut StudioApp, what: &str| {
        buf.iter_mut().for_each(|x| *x = 0.0);
        let ((), n) = alloc_guard::count(|| p.process(&mut buf, 2, 48_000.));
        if n > 0 && worst.is_empty() {
            worst = format!("{what}: {n} allocator calls in one block");
        }
        total += n;
        a.studio().clock.end_block(512, 48_000.);
        a.tick(&Input::default());
    };
    let mut run = |a: &mut StudioApp, blocks: usize, what: &str| {
        for _ in 0..blocks {
            block(a, what);
        }
    };
    run(&mut a, 4, "idle");
    // Launch a note clip, record two audio takes and a note take (with a count-in).
    a.studio_mut().launch(0, 0);
    a.studio_mut().tap_slot(4, 0);
    a.studio_mut().tap_slot(5, 1);
    a.studio_mut().tap_slot(3, 0);
    run(&mut a, 80, "launching and queueing");
    keys.note_on(62, 100);
    run(&mut a, 60, "recording notes and audio");
    keys.note_off(62);
    run(&mut a, 600, "recording");
    assert!(a.studio().p.clip(4, 0).is_some() && a.studio().p.clip(3, 0).is_some(), "the takes landed");
    // Overdub the audio clip, record automation, change the mix, scenes, stops.
    a.studio_mut().overdub_playing();
    a.studio_mut().toggle_auto_rec();
    for i in 0..30 {
        a.studio_mut().set_vol(4, 0.4 + i as f32 * 0.02);
        a.studio_mut().set_pan(4, -0.5 + i as f32 * 0.03);
        a.studio_mut().record_auto(4, AutoParam::Vol, 0.4 + i as f32 * 0.02);
        run(&mut a, 12, "automation and overdub");
    }
    a.studio_mut().toggle_auto_rec();
    run(&mut a, 40, "automation sync");
    a.studio_mut().set_bpm(97.0);
    a.studio_mut().launch_scene(0);
    run(&mut a, 120, "scene and tempo");
    a.studio_mut().stop_track(4);
    a.studio_mut().stop_all();
    run(&mut a, 40, "stops");
    // The arrangement: record a pass, then play it back with the loop on.
    a.studio_mut().set_arr_record(true);
    a.studio_mut().launch(0, 0);
    a.studio_mut().launch(4, 0);
    run(&mut a, 200, "arrangement recording");
    a.studio_mut().set_arr_record(false);
    a.studio_mut().toggle_loop();
    a.studio_mut().arr_play();
    run(&mut a, 400, "arrangement playback");
    // Edits and undo while it plays (clips swapped under a playing voice, retired objects).
    a.studio_mut().clear_clip_notes(0, 0);
    a.studio_mut().undo();
    a.studio_mut().redo();
    a.studio_mut().delete_clip(0, 0);
    run(&mut a, 80, "edits while playing");
    a.studio_mut().stop();
    a.studio_mut().play();
    run(&mut a, 40, "transport restart");
    assert_eq!(total, 0, "the audio thread touched the allocator: {worst}");
}

// ------------------------------------------------------------ pointer helpers

/// Taps the centre of the (last) hot area carrying `a`, the way a finger does.
fn tap(a: &mut StudioApp, act: A) {
    a.frame();
    let h = a.ui_state().hot.iter().rev().find(|h| h.a == act).copied().unwrap_or_else(|| panic!("no {act:?} on screen"));
    a.pointer(h.r.0 + h.r.2 / 2.0, h.r.1 + h.r.3 / 2.0);
    a.pointer(-1.0, -1.0);
}

#[cfg(test)]
fn drag(a: &mut StudioApp, act: A, from: f32, to: f32) {
    a.frame();
    let h = a.ui_state().hot.iter().rev().find(|h| h.a == act).copied().unwrap_or_else(|| panic!("no {act:?} on screen"));
    let y = h.r.1 + h.r.3 / 2.0;
    a.pointer(h.r.0 + h.r.2 * from, y);
    a.pointer(h.r.0 + h.r.2 * (from + to) / 2.0, y);
    a.pointer(h.r.0 + h.r.2 * to, y);
    a.pointer(-1.0, -1.0);
}

fn key(a: &mut StudioApp, label: &str) {
    let i = a.ui_state().kb.as_ref().unwrap().0.cells().iter().position(|c| c.label.eq_ignore_ascii_case(label)).unwrap_or_else(|| panic!("no key {label}"));
    tap(a, A::Kb(i as u8));
}

#[test]
fn a_track_is_renamed_with_the_on_screen_keyboard_by_touch_and_by_the_dpad() {
    let (mut a, _, _, _) = app();
    view(&mut a, View::Mixer);
    tap(&mut a, A::Sel(1));
    tap(&mut a, A::Rename);
    assert!(a.ui_state().kb.is_some(), "NAME opens the keyboard");
    assert!(crate::contract::hint_problems(&a.hint()).is_empty(), "{:?}", a.hint());
    // While it is open nothing under it takes a touch.
    a.frame();
    assert!(a.ui_state().hot.iter().all(|h| matches!(h.a, A::Kb(_))));
    for _ in 0..6 {
        key(&mut a, "DEL");
    }
    for c in ["k", "i", "c", "k"] {
        key(&mut a, c);
    }
    key(&mut a, "OK");
    assert!(a.ui_state().kb.is_none());
    assert_eq!(a.studio().p.tracks[1].name, "Kick");
    assert!(a.studio().hist.can_undo(), "naming is one undo step");
    // Hardware: open, move, type with SELECT, cancel with L1 + SELECT.
    tap(&mut a, A::Rename);
    a.tick(&Input { nav_x: 1, ..Default::default() });
    a.tick(&Input { knob1_press: true, ..Default::default() });
    assert!(a.ui_state().kb.as_ref().unwrap().0.text().len() > 4, "SELECT types the highlighted key");
    a.tick(&Input { shoulders: [true, false], nav_select: true, ..Default::default() });
    assert!(a.ui_state().kb.is_none());
    assert_eq!(a.studio().p.tracks[1].name, "Kick", "cancel keeps the name");
    // The new name fits its headers and reaches the screen.
    let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
    assert!(d.cells.iter().any(|c| c.text == "Kick"));
}

#[test]
fn the_time_signature_has_x_over_4_and_x_over_8_and_the_bar_follows() {
    let (mut a, _, _, _) = app();
    assert_eq!(a.studio().p.bar(), 4.0);
    tap(&mut a, A::SigUnit);
    assert_eq!(a.studio().p.sig_label(), "4/8");
    assert_eq!(a.studio().p.bar(), 2.0, "4/8 is two quarter-note beats");
    for _ in 0..2 {
        tap(&mut a, A::Sig(1));
    }
    assert_eq!(a.studio().p.sig_label(), "6/8");
    assert_eq!(a.studio().p.bar(), 3.0);
    assert_eq!(a.studio().clock.beats_per_bar.load(std::sync::atomic::Ordering::Relaxed), 3, "the shared clock counts the bar in quarter notes");
    a.studio_mut().pump();
    assert_eq!(a.studio().p.sig_label(), "6/8", "the pump does not mistake its own value for the Tempo app's");
    // It is saved, and an older project (no field) opens as x/4.
    let back = Project::from_json(&a.studio().p.to_json()).unwrap();
    assert_eq!((back.beats_per_bar, back.beat_unit), (6, 8));
    let old = a.studio().p.to_json().replace("\"beat_unit\": 8,", "");
    assert_eq!(Project::from_json(&old).unwrap().beat_unit, 4);
    // Over 8 the top number can reach 12; over 4 it stops at 7.
    for _ in 0..10 {
        let n = a.studio().p.beats_per_bar + 1;
        a.studio_mut().set_beats_per_bar(n);
    }
    assert_eq!(a.studio().p.beats_per_bar, 12);
    tap(&mut a, A::SigUnit);
    assert_eq!(a.studio().p.beats_per_bar, 7, "back over 4 the number is clamped");
    // New clips are whole bars of the new length.
    a.studio_mut().p.beat_unit = 8;
    a.studio_mut().p.beats_per_bar = 6;
    assert!(a.studio_mut().new_clip(0, 0));
    assert_eq!(a.studio().p.clip(0, 0).unwrap().len_beats() % 3.0, 0.0);
}

fn lane_pts(a: &StudioApp, p: AutoParam) -> Vec<(f64, f32)> {
    a.studio().p.clip(0, 0).and_then(|c| c.lane(p)).map(|l| l.points.clone()).unwrap_or_default()
}

fn at(a: &mut StudioApp, x: f32, y: f32) {
    a.pointer(x, y);
}

#[test]
fn the_breakpoint_editor_adds_moves_and_deletes_points_snaps_and_shapes_curves() {
    let (mut a, _, _, _) = app();
    a.studio_mut().p.rec_bars = 2;
    a.studio_mut().new_clip(0, 0);
    a.studio_mut().sel = (0, 0);
    view(&mut a, View::Clip);
    tap(&mut a, A::ClipPage(ClipPage::Auto));
    a.frame();
    let g = ui::lanes::geo(a.studio(), &a.ui_state().lane_ed).unwrap();
    // A tap on empty canvas adds a point, snapped to a 16th.
    at(&mut a, g.x(2.13), g.y(0.5));
    at(&mut a, -1.0, -1.0);
    let pts = lane_pts(&a, AutoParam::Vol);
    assert_eq!(pts.len(), 1);
    assert!((pts[0].0 - 2.25).abs() < 1e-9, "snapped to {}", pts[0].0);
    assert!((pts[0].1 - 0.5).abs() < 0.02, "value {}", pts[0].1);
    // Dragging it moves it (one undo step for the drag).
    at(&mut a, g.x(2.25), g.y(0.5));
    at(&mut a, g.x(2.6), g.y(1.0));
    at(&mut a, g.x(3.0), g.y(1.0));
    at(&mut a, -1.0, -1.0);
    let pts = lane_pts(&a, AutoParam::Vol);
    assert_eq!(pts.len(), 1, "a drag moves, it does not add");
    assert!((pts[0].0 - 3.0).abs() < 1e-9 && (pts[0].1 - 1.0).abs() < 0.02, "{pts:?}");
    // A tap on the point deletes it, and the empty lane goes with it.
    at(&mut a, g.x(3.0), g.y(1.0));
    at(&mut a, -1.0, -1.0);
    assert!(lane_pts(&a, AutoParam::Vol).is_empty());
    assert!(a.studio().p.clip(0, 0).unwrap().lane(AutoParam::Vol).is_none());
    // Undo brings back the point, then the drag, then the add.
    assert!(a.studio_mut().undo());
    assert_eq!(lane_pts(&a, AutoParam::Vol).len(), 1);
    assert!(a.studio_mut().undo());
    assert!((lane_pts(&a, AutoParam::Vol)[0].0 - 2.25).abs() < 1e-9, "undo of the drag");
    assert!(a.studio_mut().undo());
    assert!(lane_pts(&a, AutoParam::Vol).is_empty());
    // Snap off: the beat is where the finger is.
    tap(&mut a, A::LaneSnap(1));
    tap(&mut a, A::LaneSnap(1));
    tap(&mut a, A::LaneSnap(1));
    tap(&mut a, A::LaneSnap(1));
    assert_eq!(ui::lanes::snap_step(a.studio(), &a.ui_state().lane_ed), None);
    a.frame();
    at(&mut a, g.x(1.13), g.y(0.8));
    at(&mut a, -1.0, -1.0);
    assert!((lane_pts(&a, AutoParam::Vol)[0].0 - 1.13).abs() < 0.02);
    // A second point; the shape button changes the segment after the selected point.
    at(&mut a, g.x(3.0), g.y(0.2));
    at(&mut a, -1.0, -1.0);
    assert_eq!(lane_pts(&a, AutoParam::Vol).len(), 2);
    assert_eq!(a.ui_state().lane_ed.sel, Some(1));
    // Select point 0 by dragging it a little, then cycle its shape: linear, hold, smooth.
    at(&mut a, g.x(1.13), g.y(0.8));
    at(&mut a, g.x(1.13), g.y(0.9));
    at(&mut a, g.x(1.13), g.y(0.9));
    at(&mut a, -1.0, -1.0);
    assert_eq!(a.ui_state().lane_ed.sel, Some(0));
    tap(&mut a, A::LaneCurve);
    assert_eq!(a.studio().p.clip(0, 0).unwrap().lane(AutoParam::Vol).unwrap().curve_at(0), Curve::Hold);
    tap(&mut a, A::LaneCurve);
    assert_eq!(a.studio().p.clip(0, 0).unwrap().lane(AutoParam::Vol).unwrap().curve_at(0), Curve::Smooth);
    // The delete button takes the selected point.
    tap(&mut a, A::LaneDel);
    assert_eq!(lane_pts(&a, AutoParam::Vol).len(), 1);
    // Presets fill the lane; the same one again doubles the cycles.
    tap(&mut a, A::LanePreset(3));
    let one = lane_pts(&a, AutoParam::Vol).len();
    tap(&mut a, A::LanePreset(3));
    let two = lane_pts(&a, AutoParam::Vol).len();
    assert!(one > 4 && two > one, "{one} then {two}");
    let (lo, hi) = AutoParam::Vol.range();
    assert!(lane_pts(&a, AutoParam::Vol).iter().all(|p| p.1 >= lo && p.1 <= hi));
    // Zoom and scroll move the window the canvas shows.
    tap(&mut a, A::LaneZoom(1));
    tap(&mut a, A::LaneZoom(1));
    let z = ui::lanes::geo(a.studio(), &a.ui_state().lane_ed).unwrap();
    assert!((z.span - z.len / 4.0).abs() < 1e-9);
    tap(&mut a, A::LaneScroll(1));
    let z2 = ui::lanes::geo(a.studio(), &a.ui_state().lane_ed).unwrap();
    assert!(z2.b0 > z.b0);
    // Clearing removes the lane.
    tap(&mut a, A::AutoClear);
    assert!(a.studio().p.clip(0, 0).unwrap().lane(AutoParam::Vol).is_none());
}

/// Every touch target of every view: 36 px tall and 30 wide at least (the touch minimum), not only the top bar.
/// The session shows six scene rows, the mixer two pages, the arrangement five tracks, so nothing shrinks to fit.
#[test]
fn every_touch_target_of_every_view_is_at_least_36_px_tall_and_30_wide() {
    let (mut a, _, _, _) = app();
    for page in 0..2 {
        for v in View::ALL {
            view(&mut a, v);
            if v == View::Mixer && page == 1 { tap(&mut a, A::MixPage); }
            a.frame();
            let hot = a.ui_state().hot.clone();
            assert!(!hot.is_empty());
            for h in hot.iter() {
                assert!(h.r.3 >= 36.0 && h.r.2 >= 30.0, "{v:?} page {page}: {:?}@{:.0},{:.0} is {}x{}", h.a, h.r.0, h.r.1, h.r.2, h.r.3);
            }
        }
    }
}

/// Nothing was lost by the bigger targets: all sixteen scenes, the sends and pan, the returns and all eight tracks
/// of the arrangement can still be reached by taps.
#[test]
fn the_bigger_targets_keep_every_function_reachable() {
    let (mut a, _, _, _) = app();
    // Session: UP / DOWN page through the sixteen scenes, six rows show at a time, and each shown cell is hot.
    view(&mut a, View::Session);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..6 {
        a.frame();
        for h in a.ui_state().hot.iter() { if let A::Scene(s) = h.a { seen.insert(s); } }
        tap(&mut a, A::Page(0, 1));
    }
    assert_eq!(seen.len(), 16, "all scenes were on screen at some point: {seen:?}");
    a.frame();
    let slots = a.ui_state().hot.iter().filter(|h| matches!(h.a, A::Slot(..))).count();
    assert_eq!(slots, TRACKS * SESSION_ROWS);
    // Mixer: the strips page has ARM / MON / M / S and the fader; the sends page the sends and pan; PAGE flips.
    view(&mut a, View::Mixer);
    a.frame();
    let has = |a: &StudioApp, f: &dyn Fn(&A) -> bool| a.ui_state().hot.iter().any(|h| f(&h.a));
    assert!(has(&a, &|x| matches!(x, A::Arm(7))) && has(&a, &|x| matches!(x, A::Slide(Tgt::Vol(7), _))) && !has(&a, &|x| matches!(x, A::Slide(Tgt::SendA(0), _))));
    tap(&mut a, A::MixPage);
    a.frame();
    assert!(has(&a, &|x| matches!(x, A::Slide(Tgt::SendA(7), _))) && has(&a, &|x| matches!(x, A::Slide(Tgt::SendB(0), _))) && has(&a, &|x| matches!(x, A::Slide(Tgt::Pan(3), _))) && has(&a, &|x| matches!(x, A::Slide(Tgt::Master, _))) && !has(&a, &|x| matches!(x, A::Arm(0))));
    // A tap on a send slider really moves the send.
    let r = a.ui_state().hot.iter().find(|h| h.a == A::Slide(Tgt::SendA(2), true)).unwrap().r;
    a.pointer(r.0 + r.2 * 0.9, r.1 + r.3 / 2.0);
    a.pointer(-1.0, -1.0);
    assert!(a.studio().p.tracks[2].send_a > 0.6, "{}", a.studio().p.tracks[2].send_a);
    tap(&mut a, A::MixPage);
    // Arrangement: five lanes, TRK v / TRK ^ reach the other three, and the selection follows.
    view(&mut a, View::Arrange);
    a.frame();
    let lanes = |a: &StudioApp| a.ui_state().hot.iter().filter_map(|h| if let A::Lane(t) = h.a { Some(t) } else { None }).collect::<Vec<_>>();
    assert_eq!(lanes(&a), vec![0, 1, 2, 3, 4]);
    tap(&mut a, A::ArrTrack(1));
    tap(&mut a, A::ArrTrack(1));
    tap(&mut a, A::ArrTrack(1));
    tap(&mut a, A::ArrTrack(1));
    a.frame();
    assert_eq!(lanes(&a), vec![3, 4, 5, 6, 7], "stops at the last page");
    assert!(a.studio().sel.0 >= 3, "the selected track moved onto the page: {}", a.studio().sel.0);
    tap(&mut a, A::ArrTrack(-1));
    a.frame();
    assert_eq!(lanes(&a)[0], 2);
}

#[test]
fn the_top_bar_is_at_least_36_px_tall_and_30_wide() {
    let (mut a, _, _, _) = app();
    for v in View::ALL {
        view(&mut a, v);
        a.frame();
        for h in a.ui_state().hot.iter().filter(|h| h.r.1 < 1.0) {
            assert!(h.r.3 >= 36.0 && h.r.2 >= 30.0, "{v:?} {:?} is {}x{}", h.a, h.r.2, h.r.3);
        }
    }
}

// ------------------------------------------------------------------ FILE view

static FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn wait_for_export(a: &mut StudioApp) {
    for _ in 0..400 {
        a.tick(&Input::default());
        if a.studio().export.is_none() && a.ui_state().stems.is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the export did not finish: {}", a.studio().status);
}

#[test]
fn the_file_view_saves_loads_makes_new_and_exports_through_real_taps() {
    let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("portamax-studio-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("PORTAMAX_SD_DIR", &dir);
    let (mut a, _, _, _) = app();
    // A project with a note clip, an audio clip and both on the arrangement.
    {
        let st = a.studio_mut();
        st.p.name = "Song".into();
        st.new_clip(0, 0);
        st.edit_clip(0, 0, |c| c.as_midi_mut().map(|m| m.toggle(0.0, 60, 1.0, 100)).is_some());
        let sound: Vec<f32> = (0..96_000).map(|i| (i as f32 * 0.05).sin() * 0.4).collect();
        let mut ac = AudioClip::from_take(Arc::new(AudioData { samples: sound, rate: 48_000 }), 1, 120.0);
        ac.end_b = 4.0;
        st.commit(|p| {
            p.next_audio_id = 2;
            p.put(4, 0, Some(Clip::audio("Loop", ac)));
        });
        st.sync_slot(4, 0);
        assert!(st.arr_insert(4, 0, 0.0, 2));
        assert!(st.arr_insert(0, 0, 0.0, 2));
    }
    view(&mut a, View::File);
    // SAVE.
    tap(&mut a, A::FileSave);
    let pdir = dir.join("projects").join("Song.studio");
    assert!(pdir.join("project.json").exists(), "{}", a.studio().status);
    assert!(pdir.join("audio").join("1.wav").exists(), "the sound is a WAV beside it");
    assert!(!a.studio().dirty);
    a.frame();
    assert_eq!(a.ui_state().projects, vec!["Song".to_string()], "the list shows it");
    // EXPORTS: mixdown, stems, one clip, MIDI.
    tap(&mut a, A::ExpMix);
    wait_for_export(&mut a);
    assert!(a.studio().status.starts_with("Exported"), "{}", a.studio().status);
    assert!(pdir.join("exports").join("mixdown.wav").metadata().unwrap().len() > 100_000);
    tap(&mut a, A::ExpStems);
    wait_for_export(&mut a);
    assert!(pdir.join("exports").join("stem_track5.wav").exists(), "one stem per audio track with arrangement clips: {}", a.studio().status);
    a.studio_mut().sel = (4, 0);
    tap(&mut a, A::ExpClip);
    wait_for_export(&mut a);
    assert!(pdir.join("exports").join("clip_t5_s1.wav").exists(), "{}", a.studio().status);
    a.studio_mut().sel = (0, 0);
    tap(&mut a, A::ExpMidi);
    assert!(pdir.join("exports").join("clip_t1_s1.mid").exists(), "{}", a.studio().status);
    // Exporting a clip of the wrong kind says why instead of writing nothing.
    tap(&mut a, A::ExpClip);
    wait_for_export(&mut a);
    assert!(a.studio().status.contains("MIDI"), "{}", a.studio().status);
    // NEW: nothing unsaved, so one tap clears everything and goes back to SESSION.
    tap(&mut a, A::FileNew);
    assert_eq!(a.ui_state().view, View::Session);
    assert!(a.studio().p.tracks.iter().all(|t| !t.has_clips()));
    // LOAD brings it all back, sound included.
    view(&mut a, View::File);
    a.frame();
    // (Other tests share the process, and the card folder while this one runs: find the row by name.)
    let row = a.ui_state().projects.iter().position(|n| n == "Song").expect("Song is listed");
    assert!(row < 7, "on the first page");
    tap(&mut a, A::FileRow(row as u8));
    tap(&mut a, A::FileLoad);
    assert_eq!(a.ui_state().view, View::Session);
    assert_eq!(a.studio().p.name, "Song");
    assert!(a.studio().p.clip(0, 0).is_some_and(|c| c.as_midi().is_some_and(|m| m.notes.len() == 1)));
    let loaded = a.studio().p.clip(4, 0).and_then(|c| c.as_audio()).and_then(|x| x.data.clone()).expect("the sound loaded");
    assert_eq!(loaded.samples.len(), 96_000);
    assert_eq!(a.studio().p.tracks[4].arr.len(), 1, "and the arrangement");
    // Unsaved work is not thrown away by one stray tap.
    view(&mut a, View::File);
    a.studio_mut().new_clip(1, 3);
    assert!(a.studio().dirty);
    tap(&mut a, A::FileNew);
    assert!(a.studio().p.clip(1, 3).is_some(), "{}", a.studio().status);
    assert!(a.studio().status.contains("again"), "{}", a.studio().status);
    tap(&mut a, A::FileNew);
    assert!(a.studio().p.clip(1, 3).is_none(), "the second tap confirms");
    // SAVE AS NEW never overwrites.
    view(&mut a, View::File);
    a.frame();
    let before = a.ui_state().projects.len();
    tap(&mut a, A::FileSaveNew);
    tap(&mut a, A::FileSaveNew);
    a.frame();
    let names = a.ui_state().projects.clone();
    assert_eq!(names.len(), before + 2, "two saves, two projects: {names:?}");
    assert!(names.contains(&"Song".to_string()));
    // The pad layer does the same as the buttons (pad 0 = SAVE).
    a.tick(&pad(0));
    a.tick(&Input::default());
    assert!(a.studio().status.starts_with("Saved"), "{}", a.studio().status);
    let _ = std::fs::remove_dir_all(&dir);
    std::env::remove_var("PORTAMAX_SD_DIR");
}

#[test]
fn a_gamepads_l1_select_and_the_reset_binding_reset_the_focused_control_like_the_device_does() {
    // The controller map sends SELECT-with-L1-held and the Reset binding as `knob2_press`,
    // not as `nav_select`; the Studio must treat them as the reset gesture too.
    let (mut a, _, _, _) = app();
    view(&mut a, View::Mixer);
    a.tick(&Input { nav_x: 3, ..Default::default() });
    assert!(a.studio().p.tracks[0].vol > 0.95);
    a.tick(&Input { shoulders: [true, false], knob2_press: true, ..Default::default() });
    assert_eq!(a.studio().p.tracks[0].vol, 0.85, "L1 + SELECT from a gamepad");
    a.tick(&Input { nav_x: 3, ..Default::default() });
    a.tick(&Input { knob2_press: true, ..Default::default() });
    assert_eq!(a.studio().p.tracks[0].vol, 0.85, "the Reset binding on its own");
    // And that is what the real controller map produces for L1 + the touchpad (SELECT).
    {
        use crate::controller::ControllerState;
        use crate::controller_map::{b, ControllerMap, Mapper, Snapshot};
        let (m, c, mut mp) = (ControllerMap::defaults(), ControllerState::new(), Mapper::default());
        c.set_play_surface(true);
        let t = std::time::Instant::now();
        mp.apply(&m, &Snapshot::default(), &c, t);
        let mut hold = Snapshot::default();
        hold.buttons[b::L1 as usize] = true;
        hold.buttons[b::TOUCHPAD as usize] = true;
        mp.apply(&m, &hold, &c, t);
        hold.buttons[b::TOUCHPAD as usize] = false;
        mp.apply(&m, &hold, &c, t + std::time::Duration::from_millis(100));
        let input = Input { shoulders: [true, false], knob1_press: c.take_knob1_press(), knob2_press: c.take_knob2_press(), ..Default::default() };
        assert!(input.knob2_press && !input.knob1_press, "the map sends L1 + SELECT as the reset press");
        a.tick(&Input { nav_x: 3, ..Default::default() });
        assert!(a.studio().p.tracks[0].vol > 0.95);
        a.tick(&input);
        assert_eq!(a.studio().p.tracks[0].vol, 0.85);
    }
    // A plain SELECT is not a reset: it arms the track (centre).
    a.tick(&Input { knob1_press: true, nav_select: true, ..Default::default() });
    assert!(a.studio().p.tracks[0].arm);
}

#[test]
#[ignore]
fn dump_small_targets() {
    let (mut a, _, _, _) = app();
    for v in View::ALL {
        view(&mut a, v);
        a.frame();
        let mut small: Vec<String> = a.ui_state().hot.iter().filter(|h| h.r.3 < 36.0 || h.r.2 < 30.0).map(|h| format!("{:?}@{:.0},{:.0} {:.0}x{:.0}", h.a, h.r.0, h.r.1, h.r.2, h.r.3)).collect();
        small.dedup();
        eprintln!("SMALL {v:?} ({} of {}): {}", small.len(), a.ui_state().hot.len(), small.iter().take(14).cloned().collect::<Vec<_>>().join(" | "));
    }
}

/// An instrument that has published two dials, for the CLIP view's DEVICE page.
fn with_dials(a: &StudioApp) -> usize {
    let slot = a.studio().notes.declare_instrument("fake", "Fake").expect("a slot");
    let rows = vec![
        crate::app::Setting { label: "Cutoff".into(), value: "20%".into() },
        crate::app::Setting { label: "Res".into(), value: "50%".into() },
        crate::app::Setting { label: "Name".into(), value: "x".into() },
    ];
    a.studio().notes.publish_settings(slot, rows);
    a.studio().notes.publish_setting_shapes(slot, vec![crate::app::RowShape::Slider(0.2), crate::app::RowShape::Slider(0.5), crate::app::RowShape::Plain]);
    slot
}

#[test]
fn every_page_of_the_clip_view_has_touch_sized_targets_inside_the_panel() {
    let (mut a, _, _, _) = app();
    with_dials(&a);
    a.studio_mut().new_clip(0, 0);
    a.studio_mut().set_clip_device(0, 0, Some("Fake".into()));
    a.studio_mut().edit_clip(0, 0, |c| {
        let len = c.len_beats();
        let l = c.lane_id_mut(&LaneId::device("Cutoff"));
        l.insert(0.0, 0.3, len);
        l.insert(len / 2.0, 0.8, len);
        true
    });
    let clip = Clip::audio("a", AudioClip::from_take(Arc::new(AudioData { samples: vec![0.1; 96_000], rate: 48_000 }), 1, 120.0));
    a.studio_mut().p.put(4, 0, Some(clip));
    a.studio_mut().sync_slot(4, 0);
    for (sel, pages) in [((0, 0), vec![ClipPage::Edit, ClipPage::Device, ClipPage::Auto]), ((4, 0), vec![ClipPage::Edit, ClipPage::Auto])] {
        for p in pages {
            a.studio_mut().sel = sel;
            view(&mut a, View::Clip);
            tap(&mut a, A::ClipPage(p));
            if p == ClipPage::Auto && sel == (0, 0) {
                // The instrument's dial lane too.
                a.studio_mut().auto_id = LaneId::device("Cutoff");
            }
            let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
            assert!(d.cells.len() < 700, "{sel:?} {p:?}: {} cells", d.cells.len());
            for h in a.ui_state().hot.iter() {
                assert!(h.r.3 >= 36.0 && h.r.2 >= 30.0, "{sel:?} {p:?}: {:?} is {}x{}", h.a, h.r.2, h.r.3);
                assert!(h.r.0 >= 0.0 && h.r.0 + h.r.2 <= VW + 0.5 && h.r.1 + h.r.3 <= 340.5, "{sel:?} {p:?}: {:?} leaves the panel: {:?}", h.a, h.r);
            }
            for c in d.cells.iter() {
                assert!(c.x >= -0.5 && c.x + c.w <= VW + 0.5 && c.y + c.h <= VH + 0.5, "{sel:?} {p:?}: a cell leaves the panel: {:?} {:?}", c.text, (c.x, c.y, c.w, c.h));
            }
            assert!(crate::contract::hint_problems(&a.hint()).is_empty(), "{:?}", a.hint());
        }
    }
}

#[test]
fn the_device_page_shows_the_dials_and_a_touch_on_one_sends_clicks_to_the_instrument() {
    let (mut a, _, _, _) = app();
    let slot = with_dials(&a);
    a.studio_mut().new_clip(0, 0);
    a.studio_mut().sel = (0, 0);
    view(&mut a, View::Clip);
    // The header names no instrument yet; stepping PLAYS INTO gives the clip one of its own.
    tap(&mut a, A::ClipPage(ClipPage::Device));
    tap(&mut a, A::DevStep(1));
    assert_eq!(a.studio().p.clip(0, 0).unwrap().device.as_deref(), Some("Fake"));
    a.frame();
    let sliders: Vec<_> = a.ui_state().hot.iter().filter(|h| matches!(h.a, A::Slide(Tgt::Dial(_), _))).copied().collect();
    assert_eq!(sliders.len(), 2, "both dials are sliders; the text row is read-only");
    let r = sliders[0].r;
    a.pointer(r.0 + r.2 * 0.9, r.1 + r.3 / 2.0);
    a.pointer(-1.0, -1.0);
    a.studio_mut().pump();
    let edits = a.studio().notes.take_setting_edits(slot);
    assert!(!edits.is_empty() && edits.iter().all(|e| e.0 == 0 && e.1 > 0), "{edits:?}");
    // LANE opens the editor on that dial.
    tap(&mut a, A::DialLane(0));
    assert_eq!(a.studio().auto_id, LaneId::device("Cutoff"));
    assert_eq!(a.ui_state().clip_page(true), ClipPage::Auto);
    // FOLLOW TRACK clears the clip's own device.
    tap(&mut a, A::ClipPage(ClipPage::Device));
    tap(&mut a, A::DevFollow);
    assert_eq!(a.studio().p.clip(0, 0).unwrap().device, None);
}

#[test]
fn the_device_and_auto_pages_are_reachable_by_pads_and_the_dpad_too() {
    let (mut a, _, _, _) = app();
    let slot = with_dials(&a);
    a.studio_mut().new_clip(0, 0);
    a.studio_mut().sel = (0, 0);
    view(&mut a, View::Clip);
    assert_eq!(a.grid_mode_label(), Some("STEPS"));
    a.toggle_grid_mode();
    a.toggle_grid_mode();
    assert_eq!(a.grid_mode_label(), Some("DEVICE"));
    assert!(crate::contract::hint_problems(&a.hint()).is_empty(), "{:?}", a.hint());
    // Pad 7 steps the clip's instrument; the D-pad picks a dial and moves it.
    a.tick(&pad(7));
    a.tick(&Input::default());
    assert_eq!(a.studio().p.clip(0, 0).unwrap().device.as_deref(), Some("Fake"));
    a.tick(&Input { navigation_steps: 1, ..Default::default() });
    assert_eq!(a.ui_state().dev_sel, 1);
    a.tick(&Input { nav_x: 1, ..Default::default() });
    a.studio_mut().pump();
    assert!(a.studio().notes.take_setting_edits(slot).iter().any(|e| e.0 == 1 && e.1 > 0));
    // Pad 14 / 15 are UNDO / REDO here: undo takes the device off again.
    a.tick(&pad(14));
    a.tick(&Input::default());
    assert_eq!(a.studio().p.clip(0, 0).unwrap().device, None);
    // AUTO page: pad 4 fills the lane with a ramp, 13 adds a point, 15 deletes it, 3 clears.
    a.toggle_grid_mode();
    assert_eq!(a.grid_mode_label(), Some("AUTO"));
    assert!(crate::contract::hint_problems(&a.hint()).is_empty(), "{:?}", a.hint());
    a.tick(&pad(4));
    a.tick(&Input::default());
    let n = lane_pts(&a, AutoParam::Vol).len();
    assert!(n >= 2, "{n}");
    a.tick(&Input { nav_x: 1, ..Default::default() });
    a.tick(&pad(13));
    a.tick(&Input::default());
    assert!(a.ui_state().lane_ed.sel.is_some());
    a.tick(&Input { nav_x: 1, ..Default::default() });
    a.tick(&pad(15));
    a.tick(&Input::default());
    assert!(a.ui_state().lane_ed.sel.is_none());
    a.tick(&pad(3));
    a.tick(&Input::default());
    assert!(lane_pts(&a, AutoParam::Vol).is_empty());
}

#[test]
fn swing_steps_by_five_is_saved_old_projects_open_straight_and_a_knob_reaches_it() {
    let (mut a, _, _, _) = app();
    assert_eq!(a.studio().p.swing, 50);
    view(&mut a, View::Mixer);
    tap(&mut a, A::Swing(1));
    tap(&mut a, A::Swing(1));
    assert_eq!(a.studio().p.swing, 60);
    assert!((a.studio().p.swing_beats() - 0.05).abs() < 1e-9);
    for _ in 0..10 {
        tap(&mut a, A::Swing(1));
    }
    assert_eq!(a.studio().p.swing, 75, "swing stops at 75");
    let back = Project::from_json(&a.studio().p.to_json()).unwrap();
    assert_eq!(back.swing, 75);
    let mut v: serde_json::Value = serde_json::from_str(&a.studio().p.to_json()).unwrap();
    v.as_object_mut().unwrap().remove("swing");
    assert_eq!(Project::from_json(&v.to_string()).unwrap().swing, 50);
    // The hardware knob bank has it too, and every row of it answers a turn without panicking.
    let rows = a.controller_settings().unwrap();
    let i = rows.iter().position(|r| r.label == "Swing").expect("a Swing row");
    a.controller_adjust(i, -1);
    assert_eq!(a.studio().p.swing, 74);
    for k in 0..rows.len() {
        a.controller_adjust(k, 1);
        a.controller_adjust(k, -1);
    }
}

#[test]
fn the_knob_bank_has_the_track_and_clip_switches_and_the_arrangement_lanes_mute_and_solo() {
    let (mut a, _, _, _) = app();
    let rows = a.controller_settings().unwrap();
    let idx = |l: &str| rows.iter().position(|r| r.label.starts_with(l)).unwrap_or_else(|| panic!("a {l} row"));
    for l in ["Track name", "Track kind", "Records", "Plays into", "Reverse clip", "Warp clip", "Clip quantise"] { idx(l); }
    let t = a.studio().sel.0;
    let before = a.studio().p.tracks[t].kind;
    a.controller_adjust(idx("Track kind"), 1);
    assert_ne!(a.studio().p.tracks[t].kind, before, "the Track kind row switches notes and audio");
    // the arrangement draws a mute and a solo for every lane it shows, each a full-size touch target
    view(&mut a, View::Arrange);
    a.frame();
    let hot = a.ui_state().hot.clone();
    for lane in 0..5u8 {
        for (act, name) in [(A::Mute(lane), "mute"), (A::Solo(lane), "solo")] {
            let h = hot.iter().find(|h| h.a == act).unwrap_or_else(|| panic!("lane {lane} has a {name} button"));
            assert!(h.r.3 >= 36.0 && h.r.2 >= 30.0, "lane {lane} {name} is {}x{}", h.r.2, h.r.3);
        }
    }
    tap(&mut a, A::Mute(0));
    assert!(a.studio().p.tracks[0].mute);
    tap(&mut a, A::Solo(1));
    assert!(a.studio().p.tracks[1].solo && !a.studio().p.audible(0));
}

#[test]
fn a_punched_first_take_keeps_only_the_window() {
    // 8 beats of a constant signal at 24000 samples a beat; keep beats 2 to 4
    let mut x = vec![1.0f32; 192_000];
    super::ctl::punch_mask(&mut x, 24_000.0, 48_000, (2.0, 4.0));
    assert_eq!(x[1000], 0.0, "before the window is silent");
    assert_eq!(x[72_000], 1.0, "inside is untouched");
    assert_eq!(x[168_000], 0.0, "after the window is silent");
    assert!(x.iter().all(|v| (0.0..=1.0).contains(v)), "ramps only");
}

#[test]
fn templates_build_a_project_with_clips_and_say_when_no_instrument_is_there() {
    let (mut a, _, _, _) = app();
    view(&mut a, View::File);
    tap(&mut a, A::Template(1));
    let st = a.studio();
    assert_eq!(st.p.name, "Beat");
    assert_eq!(st.p.bpm, 90.0);
    assert_eq!(st.p.swing, 60);
    assert!(st.p.clip(0, 0).is_some() && st.p.clip(0, 1).is_some() && st.p.clip(1, 0).is_some());
    assert!(st.status.contains("PLAYS INTO"), "{}", st.status);
    assert!(!st.dirty);
    view(&mut a, View::File);
    tap(&mut a, A::Template(0));
    assert!(a.studio().p.metronome && a.studio().p.count_in);
    assert!(!a.studio().p.tracks.iter().any(|t| t.has_clips()));
    // Unsaved clips ask for a second tap before a template replaces them.
    view(&mut a, View::File);
    tap(&mut a, A::Template(2));
    assert_eq!(a.studio().p.name, "House");
    a.studio_mut().commit(|p| p.name = "Mine".into());
    view(&mut a, View::File);
    tap(&mut a, A::Template(1));
    assert_eq!(a.studio().p.name, "Mine", "the first tap only asks");
    view(&mut a, View::File);
    tap(&mut a, A::Template(1));
    assert_eq!(a.studio().p.name, "Beat");
}

#[test]
fn an_empty_project_shows_the_welcome_card_once_and_a_clip_or_got_it_removes_it() {
    let (mut a, _, _, _) = app();
    a.frame();
    let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
    assert!(d.cells.iter().any(|c| c.text == "WELCOME TO STUDIO"));
    tap(&mut a, A::Hello);
    a.frame();
    let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
    assert!(!d.cells.iter().any(|c| c.text == "WELCOME TO STUDIO"));
    // The grid underneath stays reachable once it is gone.
    tap(&mut a, A::Slot(7, 5));
}

#[test]
fn the_project_can_be_named_from_the_file_view() {
    let (mut a, _, _, _) = app();
    view(&mut a, View::File);
    tap(&mut a, A::RenameProject);
    assert!(a.ui_state().kb.is_some());
    a.studio_mut().rename_project("  My Song  ");
    assert_eq!(a.studio().p.name, "My Song");
    a.studio_mut().rename_project("   ");
    assert_eq!(a.studio().p.name, "My Song", "an empty name is refused");
}

#[test]
fn setup_and_params_pads_reach_signature_swing_colour_punch_and_the_clip_values() {
    let (mut a, _, _, _) = app();
    // SESSION, layer 3 (SETUP): pad 1 signature +, pad 5 swing +, pad 10 colour +, pad 13 punch.
    a.studio_mut().p.beats_per_bar = 4;
    for _ in 0..3 {
        a.cycle_layer_for_test();
    }
    assert_eq!(a.layer_name_for_test(), "SETUP");
    let (u, st) = a.ui_and_studio();
    u.act(st, A::Sig(1));
    assert_eq!(a.studio().p.beats_per_bar, 5);
    a.press_pad_for_test(0);
    a.press_pad_for_test(1);
    assert_eq!(a.studio().p.beats_per_bar, 5, "pad 1 steps down, pad 2 up");
    a.press_pad_for_test(5);
    assert_eq!(a.studio().p.swing, 55);
    let c0 = a.studio().p.tracks[0].color;
    a.press_pad_for_test(9);
    assert_ne!(a.studio().p.tracks[0].color, c0);
    a.press_pad_for_test(12);
    assert!(a.studio().p.punch_on);
    // CLIP, note clip, PARAMS layer: pad 0/1 clip length, pad 4/5 velocity, pad 8 transpose +1.
    a.studio_mut().new_clip(0, 0);
    a.studio_mut().sel = (0, 0);
    view(&mut a, View::Clip);
    for _ in 0..4 {
        a.cycle_layer_for_test();
    }
    assert_eq!(a.layer_name_for_test(), "PARAMS");
    a.studio_mut().edit_clip(0, 0, |c| c.as_midi_mut().map(|m| m.notes.push(crate::apps::studio::model::Note { start: 0.0, len: 0.25, key: 60, vel: 90 })).is_some());
    a.press_pad_for_test(8);
    assert_eq!(a.studio().p.clip(0, 0).unwrap().as_midi().unwrap().notes[0].key, 61);
    let v0 = a.ui_state().vel;
    a.press_pad_for_test(5);
    assert!(a.ui_state().vel > v0);
    let bars0 = a.studio().p.clip(0, 0).unwrap().len_beats();
    a.press_pad_for_test(1);
    assert!(a.studio().p.clip(0, 0).unwrap().len_beats() > bars0);
}

#[test]
fn the_knob_bank_reaches_signature_colour_clip_values_and_punch() {
    let (mut a, _, _, _) = app();
    a.studio_mut().new_clip(0, 0);
    a.studio_mut().sel = (0, 0);
    let rows = a.controller_settings().unwrap();
    let idx = |l: &str| rows.iter().position(|r| r.label == l).unwrap_or_else(|| panic!("no row {l}"));
    let b0 = a.studio().p.beats_per_bar;
    a.controller_adjust(idx("Beats per bar"), 1);
    assert_eq!(a.studio().p.beats_per_bar, b0 + 1);
    a.controller_adjust(idx("Beat unit"), 1);
    assert_eq!(a.studio().p.beat_unit, 8);
    let c0 = a.studio().p.tracks[0].color;
    a.controller_adjust(idx("Track colour"), 1);
    assert_ne!(a.studio().p.tracks[0].color, c0);
    let l0 = a.studio().p.clip(0, 0).unwrap().len_beats();
    a.controller_adjust(idx("Clip length"), 1);
    assert!(a.studio().p.clip(0, 0).unwrap().len_beats() > l0);
    let v0 = a.ui_state().vel;
    a.controller_adjust(idx("Velocity"), -1);
    assert!(a.ui_state().vel < v0);
    a.controller_adjust(idx("Note length"), 1);
    a.controller_adjust(idx("Punch"), 1);
    assert!(a.studio().p.punch_on);
    a.controller_adjust(idx("Punch out"), 1);
    assert_eq!(a.studio().p.punch_out, 5.0);
    a.controller_adjust(idx("Punch in"), 1);
    assert_eq!(a.studio().p.punch_in, 1.0);
}

#[test]
fn the_arrangement_draws_what_its_clips_hold_and_a_live_meter_per_lane() {
    let (mut a, _, _, _) = app();
    a.studio_mut().new_clip(0, 0);
    a.studio_mut().edit_clip(0, 0, |c| c.as_midi_mut().map(|m| { for i in 0..8 { m.notes.push(crate::apps::studio::model::Note { start: i as f64 * 0.5, len: 0.25, key: 60 + (i % 4) as u8, vel: 100 }); } }).is_some());
    a.studio_mut().sel = (0, 0);
    view(&mut a, View::Arrange);
    for _ in 0..2 {
        let (u, st) = a.ui_and_studio();
        u.act(st, A::ArrZoom(1));
    }
    let before = match a.slint_extra() { SlintExtra::Daw(d) => d.cells.len(), _ => panic!() };
    {
        let (u, st) = a.ui_and_studio();
        u.act(st, A::ArrIns);
    }
    a.frame();
    let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
    assert!(d.cells.len() > before + 4, "the note preview adds cells: {} -> {}", before, d.cells.len());
    assert!(d.cells.len() < 700);
}
