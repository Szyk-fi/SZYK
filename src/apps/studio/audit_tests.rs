//! Audit tests: paths the first test files never reached (found by walking every control of every view).

use super::tests::app;
use super::*;
use crate::app::SlintExtra;

fn view(a: &mut StudioApp, v: View) {
    let (u, st) = a.ui_and_studio();
    u.set_view(st, v);
}

fn tap(a: &mut StudioApp, act: A) {
    a.frame();
    let h = a.ui_state().hot.iter().rev().find(|h| h.a == act).copied().unwrap_or_else(|| panic!("no {act:?} on screen"));
    a.pointer(h.r.0 + h.r.2 / 2.0, h.r.1 + h.r.3 / 2.0);
    a.pointer(-1.0, -1.0);
}

/// Presses the slider `act` at the fraction `f` of its width.
fn slide_to(a: &mut StudioApp, act: A, f: f32) {
    a.frame();
    let h = a.ui_state().hot.iter().rev().find(|h| h.a == act).copied().unwrap_or_else(|| panic!("no {act:?} on screen"));
    // The hot area is half open on the right, so the very end is its last pixel.
    a.pointer(h.r.0 + (h.r.2 * f).min(h.r.2 - 0.5), h.r.1 + h.r.3 / 2.0);
    a.pointer(-1.0, -1.0);
}

fn dpad(a: &mut StudioApp, nav_x: i32, dy: i32) {
    a.tick(&Input { nav_x, navigation_steps: dy, ..Default::default() });
}

fn sound(secs: f32) -> Arc<AudioData> {
    Arc::new(AudioData { samples: (0..(48_000.0 * secs) as usize).map(|i| (i as f32 * 0.05).sin() * 0.4).collect(), rate: 48_000 })
}

/// A project with a note clip (T1 S1), an audio clip (T5 S1) and both placed on the arrangement.
fn busy(a: &mut StudioApp) {
    let st = a.studio_mut();
    st.new_clip(0, 0);
    st.edit_clip(0, 0, |c| c.as_midi_mut().map(|m| m.toggle(0.0, 60, 1.0, 100)).is_some());
    let mut ac = AudioClip::from_take(sound(2.0), 1, 120.0);
    ac.end_b = 4.0;
    st.commit(|p| {
        p.next_audio_id = 2;
        p.put(4, 0, Some(Clip::audio("Loop", ac)));
    });
    st.sync_slot(4, 0);
    assert!(st.arr_insert(4, 0, 0.0, 2));
    assert!(st.arr_insert(0, 0, 0.0, 2));
}

#[test]
fn trimming_a_clip_whose_sound_file_is_missing_does_nothing_instead_of_panicking() {
    // A missing WAV loads as silence (data = None, 0 beats of sound); `clamp` with crossed bounds panics.
    let (mut a, _, _, _) = app();
    let mut ac = AudioClip::from_take(sound(2.0), 1, 120.0);
    ac.end_b = 4.0;
    ac.data = None;
    a.studio_mut().commit(|p| p.put(4, 0, Some(Clip::audio("Lost", ac))));
    a.studio_mut().sel = (4, 0);
    view(&mut a, View::Clip);
    for w in 0..4 {
        tap(&mut a, A::Trim(w));
    }
    let c = a.studio().p.clip(4, 0).unwrap().as_audio().unwrap().clone();
    assert_eq!((c.start_b, c.end_b), (0.0, 4.0), "nothing to trim without sound");
    // Pads and D-pad take the same road.
    for i in 0..4 {
        a.tick(&Input { grid: { let mut g = [false; 16]; g[i] = true; g }, ..Default::default() });
        a.tick(&Input::default());
    }
    dpad(&mut a, 1, 0);
    dpad(&mut a, -1, 0);
    // A sound shorter than one step cannot cross the bounds either.
    let mut tiny = AudioClip::from_take(sound(0.05), 2, 120.0);
    tiny.end_b = tiny.data_beats();
    a.studio_mut().commit(|p| p.put(5, 0, Some(Clip::audio("Tiny", tiny))));
    a.studio_mut().sel = (5, 0);
    for w in 0..4 {
        tap(&mut a, A::Trim(w));
    }
}

#[test]
fn every_control_of_every_view_can_be_tapped_with_clips_loaded_without_a_panic() {
    // Files are written by FILE actions; those are covered by the FILE test with a scratch card.
    let skip = |x: &A| matches!(x, A::FileSave | A::FileSaveNew | A::FileLoad | A::FileNew | A::ExpMix | A::ExpStems | A::ExpClip | A::ExpMidi | A::Kb(_));
    for view_now in View::ALL {
        for sel in [(0usize, 0usize), (4, 0), (7, 15), (2, 9)] {
            let (mut a, _, _, _) = app();
            busy(&mut a);
            a.studio_mut().sel = sel;
            a.studio_mut().p.tracks[sel.0].arm = true;
            view(&mut a, view_now);
            a.frame();
            let acts: Vec<A> = a.ui_state().hot.iter().map(|h| h.a).filter(|x| !skip(x)).collect();
            assert!(!acts.is_empty(), "{view_now:?} has controls");
            for act in acts {
                // Each control on a fresh app so one tap cannot hide the next; keep the view.
                let (mut a, _, _, _) = app();
                busy(&mut a);
                a.studio_mut().sel = sel;
                view(&mut a, view_now);
                a.frame();
                let Some(h) = a.ui_state().hot.iter().rev().find(|h| h.a == act).copied() else { continue };
                for f in [0.1f32, 0.5, 0.95] {
                    a.pointer(h.r.0 + h.r.2 * f, h.r.1 + h.r.3 * 0.5);
                    a.pointer(h.r.0 + h.r.2 * (f + 0.03).min(1.0), h.r.1 + h.r.3 * 0.6);
                    a.pointer(-1.0, -1.0);
                    a.tick(&Input::default());
                    let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
                    assert!(!d.cells.is_empty());
                }
            }
        }
    }
}

#[test]
fn the_reverb_size_and_the_delay_time_and_feedback_have_sliders_on_the_sends_page() {
    let (mut a, _, _, _) = app();
    view(&mut a, View::Mixer);
    tap(&mut a, A::MixPage);
    let before = (a.studio().p.reverb_size, a.studio().p.delay_beats, a.studio().p.delay_fb);
    assert_eq!(before, (0.6, 0.75, 0.4));
    slide_to(&mut a, A::Slide(Tgt::RevSize, true), 0.95);
    slide_to(&mut a, A::Slide(Tgt::DlyTime, true), 0.5);
    slide_to(&mut a, A::Slide(Tgt::DlyFb, true), 0.5);
    let p = &a.studio().p;
    assert!(p.reverb_size > 0.9, "size follows the finger: {}", p.reverb_size);
    assert_eq!(p.delay_beats % 0.25, 0.0, "delay time snaps to sixteenths");
    assert!((p.delay_beats - 2.25).abs() < 0.3, "half way is about two beats: {}", p.delay_beats);
    assert!((p.delay_fb - 0.475).abs() < 0.06, "feedback: {}", p.delay_fb);
    assert!(a.studio().dirty);
    // The engine got them (the Globals command), and the values survive a save.
    let g = a.studio().globals();
    assert_eq!((g.rev_size, g.del_beats, g.del_fb), (p.reverb_size, p.delay_beats, p.delay_fb));
    let q = Project::from_json(&p.to_json()).unwrap();
    assert_eq!((q.reverb_size, q.delay_beats, q.delay_fb), (p.reverb_size, p.delay_beats, p.delay_fb));
    // The labels show what the sliders hold.
    a.frame();
    let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
    assert!(d.cells.iter().any(|c| c.text.starts_with("REV SIZE")));
    assert!(d.cells.iter().any(|c| c.text.starts_with("DLY TIME")));
    assert!(d.cells.iter().any(|c| c.text.starts_with("DLY FEEDBACK")));
    // The extremes: the shortest delay is a sixteenth, the longest four beats; feedback never reaches 0.95.
    slide_to(&mut a, A::Slide(Tgt::DlyTime, true), 0.0);
    assert_eq!(a.studio().p.delay_beats, 0.25);
    slide_to(&mut a, A::Slide(Tgt::DlyTime, true), 1.0);
    assert_eq!(a.studio().p.delay_beats, 4.0);
    slide_to(&mut a, A::Slide(Tgt::DlyFb, true), 1.0);
    assert!(a.studio().p.delay_fb <= 0.95 + 1e-6);
    // The slider draws where the value is.
    for k in 0..16 {
        let beats = 0.25 + k as f64 * 0.25;
        assert_eq!(delay_beats_from(delay_fraction(beats)), beats);
    }
}

#[test]
fn the_arrangement_dpad_scrolls_to_the_track_it_reaches() {
    let (mut a, _, _, _) = app();
    view(&mut a, View::Arrange);
    for _ in 0..7 {
        dpad(&mut a, 0, 1);
    }
    assert_eq!(a.studio().sel.0, 7);
    a.frame();
    assert!(a.ui_state().hot.iter().any(|h| h.a == A::Lane(7)), "track 8 shows five lanes at a time");
    for _ in 0..7 {
        dpad(&mut a, 0, -1);
    }
    a.frame();
    assert!(a.ui_state().hot.iter().any(|h| h.a == A::Lane(0)));
}

#[test]
fn the_mixer_dpad_focus_is_on_the_page_that_shows_it_and_is_drawn() {
    let (mut a, _, _, _) = app();
    view(&mut a, View::Mixer);
    let outlines = |a: &mut StudioApp| {
        let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
        // The focus outline is the only accent-line, fill-less cell in a strip column besides the cursor box.
        d.cells.iter().filter(|c| c.fill.k == 0 && c.line.k == 2 && c.x < 600.0).count()
    };
    let with_focus = outlines(&mut a); // volume is focused on STRIPS
    assert_eq!(a.ui_state().mix_page, 0);
    dpad(&mut a, 0, 1); // pan
    assert_eq!(a.ui_state().mix_page, 1, "pan is on SENDS");
    assert_eq!(outlines(&mut a), with_focus, "the focused control is outlined there");
    dpad(&mut a, 0, 1);
    dpad(&mut a, 0, 1);
    assert_eq!(a.ui_state().mix_page, 1);
    assert_eq!(outlines(&mut a), with_focus, "send B too");
    // Looking at STRIPS with the focus on a SENDS control: nothing is outlined there.
    tap(&mut a, A::MixPage);
    assert_eq!(a.ui_state().mix_page, 0);
    assert_eq!(outlines(&mut a), with_focus - 1);
    dpad(&mut a, 0, -1);
    dpad(&mut a, 0, -1);
    dpad(&mut a, 0, -1);
    assert_eq!(a.ui_state().mix_page, 0, "volume is on STRIPS");
    assert_eq!(outlines(&mut a), with_focus);
}

#[test]
fn free_length_recording_says_free_in_the_status_line() {
    let (mut a, _, _, _) = app();
    a.studio_mut().p.rec_bars = 0;
    a.frame();
    let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
    assert!(d.cells.iter().any(|c| c.text.contains("rec free")));
    assert!(!d.cells.iter().any(|c| c.text.contains("rec 0b")));
    a.studio_mut().p.rec_bars = 4;
    let SlintExtra::Daw(d) = a.slint_extra() else { panic!() };
    assert!(d.cells.iter().any(|c| c.text.contains("rec 4b")));
}

#[test]
fn a_damaged_project_file_cannot_ask_for_absurd_settings() {
    let mut p = Project::default();
    p.rec_bars = 4_000_000_000;
    p.master = 99.0;
    p.reverb_size = -3.0;
    p.delay_fb = 7.0;
    p.delay_beats = 900.0;
    p.loop_a = 32.0;
    p.loop_b = 8.0;
    p.beats_per_bar = 12; // over 4 allows 7
    p.tracks[2].vol = 50.0;
    p.tracks[2].send_a = -1.0;
    p.tracks[2].name = "a name much longer than twelve".into();
    let q = Project::from_json(&p.to_json()).unwrap();
    assert_eq!(q.rec_bars, 2);
    assert_eq!(q.master, 1.5);
    assert_eq!(q.reverb_size, 0.0);
    assert_eq!(q.delay_fb, 0.95);
    assert_eq!(q.delay_beats, 4.0);
    assert!(q.loop_b >= q.loop_a + q.bar(), "{} {}", q.loop_a, q.loop_b);
    assert_eq!(q.beats_per_bar, 7);
    assert_eq!(q.tracks[2].vol, 1.5);
    assert_eq!(q.tracks[2].send_a, 0.0);
    assert_eq!(q.tracks[2].name.chars().count(), 12);
    // A sane project loads unchanged.
    let ok = Project::default();
    let r = Project::from_json(&ok.to_json()).unwrap();
    assert_eq!((r.rec_bars, r.master, r.reverb_size, r.delay_beats, r.delay_fb, r.loop_a, r.loop_b), (ok.rec_bars, ok.master, ok.reverb_size, ok.delay_beats, ok.delay_fb, ok.loop_a, ok.loop_b));
}

#[test]
fn the_first_plus_on_a_note_tracks_source_picker_lands_on_studio_live() {
    let (mut a, _, _, notes) = app();
    let _keys = notes.register_source_routed("Keys", crate::note_bus::NONE);
    view(&mut a, View::Mixer);
    tap(&mut a, A::Sel(0));
    assert_eq!(a.studio().p.tracks[0].rec_from, None, "a new note track has no source picked");
    tap(&mut a, A::InputStep(1));
    assert_eq!(a.studio().p.tracks[0].rec_from.as_deref(), Some("Studio Live"), "the pads and a MIDI keyboard come first");
    tap(&mut a, A::InputStep(1));
    assert_ne!(a.studio().p.tracks[0].rec_from.as_deref(), Some("Studio Live"));
    tap(&mut a, A::InputStep(-1));
    assert_eq!(a.studio().p.tracks[0].rec_from.as_deref(), Some("Studio Live"));
    // Stepping down from nothing goes to the far end of the list.
    a.studio_mut().p.tracks[1].rec_from = None;
    tap(&mut a, A::Sel(1));
    tap(&mut a, A::InputStep(-1));
    let last = a.studio().note_sources().last().cloned();
    assert_eq!(a.studio().p.tracks[1].rec_from, last);
}

#[test]
fn saving_a_new_project_never_writes_over_one_that_is_already_on_the_card() {
    let root = std::env::temp_dir().join(format!("portamax-studio-unused-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let make = |n: &str| {
        let d = root.join(format!("{}.studio", persist::clean_name(n)));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("project.json"), "{}").unwrap();
    };
    assert_eq!(persist::unused_name(&root, "Untitled"), "Untitled", "a free name stays");
    make("Untitled");
    assert_eq!(persist::unused_name(&root, "Untitled"), "Untitled 2");
    make("Untitled 2");
    assert_eq!(persist::unused_name(&root, "Untitled"), "Untitled 3");
    assert_eq!(persist::unused_name(&root, "Song"), "Song");
    make("A-B");
    assert_eq!(persist::unused_name(&root, "A/B"), "A/B 2", "names that clean to the same folder clash");
    // A folder without a project file is not a project.
    std::fs::create_dir_all(root.join("Empty.studio")).unwrap();
    assert_eq!(persist::unused_name(&root, "Empty"), "Empty");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_autosave_is_a_row_of_the_file_list_that_restores_the_project_it_holds() {
    let dir = std::env::temp_dir().join(format!("portamax-studio-autosave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (mut a, _, _, _) = app();
    assert!(!a.studio().project_list().iter().any(|n| n == persist::AUTOSAVE_ENTRY), "no autosave, no row");
    a.studio_mut().autosave = Some(dir.clone());
    assert!(!a.studio().project_list().iter().any(|n| n == persist::AUTOSAVE_ENTRY), "a folder with no project in it is no row either");
    // Work, then the 30 second autosave writes the project (here by hand, the same call).
    a.studio_mut().new_clip(0, 3);
    a.studio_mut().edit_clip(0, 3, |c| c.as_midi_mut().map(|m| m.toggle(0.0, 62, 1.0, 90)).is_some());
    a.studio_mut().p.name = "Wip".into();
    persist::save(&a.studio().p, &dir).unwrap();
    assert_eq!(a.studio().project_list().last().map(String::as_str), Some(persist::AUTOSAVE_ENTRY));
    // A different session: new project, then LOAD the row.
    a.studio_mut().new_project();
    assert!(a.studio().p.clip(0, 3).is_none());
    view(&mut a, View::File);
    let n = a.ui_state().projects.len();
    assert!(n >= 1 && a.ui_state().projects.last().map(String::as_str) == Some(persist::AUTOSAVE_ENTRY), "the FILE view lists it");
    {
        let (u, st) = a.ui_and_studio();
        u.file_sel = n - 1;
        u.act(st, A::FileLoad);
    }
    let st = a.studio();
    assert!(st.p.clip(0, 3).and_then(|c| c.as_midi()).is_some_and(|m| m.notes.len() == 1), "the notes are back");
    assert_eq!(st.p.name, "Wip");
    assert!(st.dir.is_none(), "it is not a saved project: SAVE decides where it goes");
    assert!(st.dirty, "and it counts as unsaved");
    assert!(st.status.contains("autosave"), "{}", st.status);
    // With no autosave folder configured the row cannot be loaded.
    a.studio_mut().autosave = None;
    assert!(!a.studio_mut().load_project(persist::AUTOSAVE_ENTRY));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doubling_a_note_clip_stops_at_sixteen_bars() {
    let (mut a, _, _, _) = app();
    a.studio_mut().p.rec_bars = 8;
    a.studio_mut().new_clip(0, 0);
    a.studio_mut().sel = (0, 0);
    a.studio_mut().edit_clip(0, 0, |c| c.as_midi_mut().map(|m| m.toggle(0.0, 60, 1.0, 100)).is_some());
    view(&mut a, View::Clip);
    let len = |a: &StudioApp| a.studio().p.clip(0, 0).unwrap().len_beats();
    assert_eq!(len(&a), 32.0, "8 bars of 4");
    tap(&mut a, A::Double);
    assert_eq!(len(&a), 64.0, "16 bars");
    tap(&mut a, A::Double);
    assert_eq!(len(&a), 64.0, "the longest clip is 16 bars");
    assert!(a.studio().status.contains("16 bars"), "{}", a.studio().status);
}
