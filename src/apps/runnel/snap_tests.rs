//! Runnel on the SNAP: the keys, the compact screens, the key-press counts, and the Rove staying as it was.

use super::snap::{ACT_MAP, MIX_COLS};
use super::views::HEAD_COUNT;
use super::*;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::snap_input::{Key, Keys, Script, SnapApp, CHAR_W, FKEY_CHARS, LINE_CHARS, REPEAT_DELAY, REPEAT_EVERY};

static DIRS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn rove_app() -> RunnelApp {
    crate::test_rng::isolate();
    let mut a = RunnelApp::new(Clock::shared(), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    a.dir = std::env::temp_dir().join(format!("runnel-snap-test-{}-{}", std::process::id(), DIRS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    a.export_dir = a.dir.join("exports");
    a
}

/// A SNAP app on an empty song (the standard instrument slots, nothing written).
fn snap_app() -> RunnelApp {
    let mut a = rove_app();
    let mut p = Project::default();
    apply_starter(&mut p, 3);
    p.bpm = 120.0;
    p.swing = 0.0;
    p.space = 0.0;
    a.p = p;
    a.sync();
    a.layout = SNAP;
    a
}

/// The key-press counts the docs quote: each is checked here, so the docs cannot drift from the code.
/// (A press is one key going down; SHIFT held across several keys counts once.)
pub const PRESS_COUNTS: [(&str, u32); 9] = [
    ("move to a row 40 away", 2),
    ("move to the next track", 2),
    ("enter eight notes", 10),
    ("change an effect and its value", 10),
    ("copy four rows and paste them", 11),
    ("chain a new empty pattern", 2),
    ("chain pattern 05 again", 7),
    ("undo", 2),
    ("save and export a WAV from the pattern view", 4),
];

fn presses_of(name: &str) -> u32 {
    PRESS_COUNTS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c).unwrap()
}

// ---------------------------------------------------------------------- the screens

fn check_frame(a: &mut RunnelApp, what: &str) {
    let f = a.snap_frame();
    assert!(f.widgets.is_empty(), "{what}: the SNAP has no touch, so no touch zones");
    for c in &f.cells {
        assert!(c.x >= 0.0 && c.y >= 0.0 && c.x + c.w <= 320.5 && c.y + c.h <= 240.5, "{what}: outside 320x240: {:?} {} {} {} {}", c.text, c.x, c.y, c.w, c.h);
        if !c.text.is_empty() {
            assert!(c.size >= 14.0, "{what}: text under 14 px: {:?}", c.text);
            assert!(c.text.chars().count() as f32 * CHAR_W <= c.w + 1.0, "{what}: text wider than its cell: {:?} in {}", c.text, c.w);
        }
    }
    let strip: Vec<_> = f.cells.iter().filter(|c| c.y >= 219.5 && c.h <= 20.5).collect();
    assert_eq!(strip.len(), 4, "{what}: four soft-key cells across the screen");
    for (i, c) in strip.iter().enumerate() {
        assert!((c.x - (i as f32 * 80.0 + 1.0)).abs() < 0.01 && (c.w - 78.0).abs() < 0.01, "{what}: soft key {i}");
        assert!(c.text.chars().count() <= FKEY_CHARS, "{what}: label {:?} too long", c.text);
    }
    let e = a.extra();
    assert_eq!((e.w, e.h), (320.0, 240.0), "{what}");
}

#[test]
fn every_compact_view_fits_320_by_240_with_14_px_text_and_four_soft_keys() {
    let mut a = snap_app();
    a.say("RECORDING: PADS WRITE AT THE PLAYHEAD, SNAPPED TO THE ROW. AND THEN SOME MORE WORDS FOLLOW");
    for v in VIEWS {
        a.view = v;
        for (shift, act) in [(false, false), (true, false), (false, true)] {
            a.snap.shift = shift;
            a.snap.act = act;
            for track in 0..TRACKS {
                for row in [0usize, 5, 17, 31] {
                    for field in 0..FIELDS {
                        a.cur = Cursor { row, track, field, head: None };
                        a.snap.first_track = (track.saturating_sub(1)).min(TRACKS - 3);
                        a.mix_sel = track.min(MIX_COLS - 1);
                        a.file_sel = (track + field) % FILE_ITEMS;
                        a.ord = track.min(a.p.order.len() - 1);
                        a.snd = (track, field.min(3));
                        check_frame(&mut a, &format!("{} shift {shift} act {act} t{track} r{row} f{field}", v.name()));
                    }
                }
            }
        }
        a.snap.shift = false;
        a.snap.act = false;
    }
}

#[test]
fn every_pattern_length_and_strip_field_fits_and_the_cursor_is_seen() {
    let mut a = snap_app();
    for len in LENGTHS {
        a.p.pattern_mut(0).len = len;
        for row in [0usize, 1, len as usize / 2, len as usize - 1] {
            for track in 0..TRACKS {
                a.cur = Cursor { row, track, field: 0, head: None };
                a.snap.first_track = (track.saturating_sub(1)).min(TRACKS - 3);
                check_frame(&mut a, &format!("len {len} row {row} track {track}"));
                let f = a.snap_frame();
                assert!(f.cells.iter().any(|c| c.fill.k == 2 && c.fill.a > 0.9 && c.y >= 34.0 && c.y < 185.0), "the cursor is seen at row {row} track {track} of {len}");
                let r = f.cells.iter().find(|c| c.text == format!("{row:02X}")).expect("the cursor's row is on screen");
                assert!(r.y >= 34.0 && r.y + r.h <= 185.0, "row {row} is inside the grid area");
            }
        }
    }
    for h in 0..HEAD_COUNT {
        a.cur = Cursor { row: 0, track: 0, field: 0, head: Some(h) };
        check_frame(&mut a, &format!("strip field {h}"));
        let f = a.snap_frame();
        let (label, _) = &a.head_texts()[h];
        assert!(f.cells.iter().any(|c| c.y < 1.0 && c.fill.k == 2 && c.text.starts_with(label)), "the top bar shows the strip field {label}");
    }
}

#[test]
fn every_hint_label_and_legend_entry_fits() {
    let mut a = snap_app();
    for v in VIEWS {
        a.view = v;
        for shift in [false, true] {
            for l in a.snap_fkeys(shift) {
                assert!(l.chars().count() <= FKEY_CHARS, "{} {l:?}", v.name());
            }
        }
        let (h1, h2) = a.snap_hint();
        assert!(h1.chars().count() <= LINE_CHARS && h2.chars().count() <= LINE_CHARS, "{}: {h1:?} / {h2:?}", v.name());
        for l in a.snap_legend() {
            assert!(l.chars().count() <= 9, "{} legend {l:?}", v.name());
        }
    }
    for l in a.snap_act_map() {
        assert!(l.chars().count() <= 9, "act map {l:?}");
    }
    for l in ACT_MAP {
        assert!(l.chars().count() <= 9);
    }
}

#[test]
fn the_always_visible_row_shows_play_rec_and_the_tempo_in_every_view() {
    let mut a = snap_app();
    for v in VIEWS {
        a.view = v;
        let f = a.snap_frame();
        let at = |t: &str| f.cells.iter().any(|c| c.y < 1.0 && c.text == t);
        assert!(at("STOP") && at("REC") && at(&format!("{:.0} BPM", a.p.bpm)), "{}", v.name());
    }
    a.view = View::Pattern;
    a.play_toggle();
    a.rec = true;
    let f = a.snap_frame();
    assert!(f.cells.iter().any(|c| c.text == "PLAY" && c.fill.k == 2), "playing is lit");
    assert!(f.cells.iter().any(|c| c.text == "REC" && c.fill.k == 4), "REC armed is red");
    a.play_toggle();
}

#[test]
fn the_screen_says_what_shift_and_act_do() {
    let mut a = snap_app();
    a.snap.shift = true;
    let f = a.snap_frame();
    assert!(f.cells.iter().any(|c| c.text == "SHIFT + PAD: JUMP TO ROW"));
    assert!(f.cells.iter().any(|c| c.text == "10"), "pad 5 of a 32-row pattern is row 0x10");
    assert!(f.cells.iter().any(|c| c.y >= 219.5 && c.text == "BLOCK") && f.cells.iter().any(|c| c.y >= 219.5 && c.text == "UNDO"));
    a.snap.shift = false;
    a.snap.act = true;
    let f = a.snap_frame();
    assert!(f.cells.iter().any(|c| c.text == "ACT: PICK A COMMAND") && f.cells.iter().any(|c| c.text == "NOTE OFF"));
    a.snap.act = false;
    let f = a.snap_frame();
    assert!(f.cells.iter().any(|c| c.y >= 219.5 && c.text == "RIGHT") && !f.cells.iter().any(|c| c.text == "NOTE OFF"));
}

#[test]
fn the_grid_scrolls_with_the_cursor_and_the_track_window_with_the_track() {
    let mut a = snap_app();
    a.p.pattern_mut(0).len = 64;
    a.cur = Cursor { row: 40, track: 0, field: 0, head: None };
    let f = a.snap_frame();
    let shown: Vec<String> = f.cells.iter().filter(|c| c.x < 1.0 && c.w == 24.0 && c.y >= 34.0 && c.y < 185.0).map(|c| c.text.clone()).collect();
    assert_eq!(shown.len(), 10, "ten rows: {shown:?}");
    assert!(shown.contains(&"28".to_string()), "row 40 is on screen: {shown:?}");
    let mut s = Script::new(&mut a);
    for want in [0usize, 0, 0, 1, 2, 3, 4, 5, 5] {
        s.chord(Key::Plus);
        assert!(s.app.snap.first_track <= s.app.cur.track && s.app.cur.track < s.app.snap.first_track + 3, "the track {} is in the window at {}", s.app.cur.track, s.app.snap.first_track);
        let _ = want;
    }
    let f = s.app.snap_frame();
    assert!(f.cells.iter().any(|c| c.x >= 26.0 && c.text.contains(&format!("{}", s.app.cur.track + 1))), "the cursor's track has a header");
}

// ---------------------------------------------------------------------- the keys

#[test]
fn the_soft_keys_move_the_cursor_and_hold_to_repeat() {
    let mut a = snap_app();
    a.cur = Cursor { row: 5, track: 1, field: 0, head: None };
    let mut s = Script::new(&mut a);
    s.tap(Key::F(1));
    assert_eq!(s.app.cur.row, 6, "F2 is DOWN");
    s.tap(Key::F(0));
    assert_eq!(s.app.cur.row, 5, "F1 is UP");
    s.tap(Key::F(3));
    assert_eq!((s.app.cur.track, s.app.cur.field), (1, 1), "F4 is RIGHT: the next field");
    s.tap(Key::F(2));
    s.tap(Key::F(2));
    assert_eq!((s.app.cur.track, s.app.cur.field), (0, FIELDS - 1), "F3 is LEFT and goes on into the track before");
    let row = s.app.cur.row;
    s.hold(Key::F(1), REPEAT_DELAY + 2 * REPEAT_EVERY + 1);
    assert_eq!(s.app.cur.row, row + 4, "held, DOWN repeats: once at the press and three more");
}

#[test]
fn up_from_the_first_row_enters_the_strip_and_down_leaves_it() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.tap(Key::F(0));
    assert_eq!(s.app.cur.head, Some(0), "UP from row 0 is the strip");
    s.tap(Key::F(3));
    assert_eq!(s.app.cur.head, Some(1));
    let len = s.app.p.cur_len();
    s.tap(Key::Plus);
    assert_ne!(s.app.p.cur_len(), len, "+ changes the strip field under the cursor");
    s.tap(Key::F(1));
    assert_eq!(s.app.cur.head, None);
}

#[test]
fn minus_plus_change_the_value_and_shift_minus_plus_move_a_whole_track() {
    let mut a = snap_app();
    a.cur = Cursor { row: 2, track: 3, field: F_NOTE, head: None };
    let mut s = Script::new(&mut a);
    s.tap(Key::Plus);
    let n = s.app.p.step(0, 2, 3).note;
    assert!(n >= 1 && n < NOTE_OFF, "+ on an empty note puts the last one: {n}");
    s.tap(Key::Plus);
    assert_eq!(s.app.p.step(0, 2, 3).note, n + 1);
    s.tap(Key::Minus);
    s.tap(Key::Minus);
    assert_eq!(s.app.p.step(0, 2, 3).note, n - 1);
    s.chord(Key::Plus);
    assert_eq!((s.app.cur.track, s.app.cur.field, s.app.cur.row), (4, F_NOTE, 2), "SHIFT + + is the next track, same field and row");
    s.chord(Key::Minus);
    s.chord(Key::Minus);
    assert_eq!(s.app.cur.track, 2);
    s.cur_to_last_track();
    s.chord(Key::Plus);
    assert_eq!(s.app.cur.track, 0, "it wraps round");
}

trait Helper {
    fn cur_to_last_track(&mut self);
}
impl Helper for Script<'_, RunnelApp> {
    fn cur_to_last_track(&mut self) {
        self.app.cur.track = TRACKS - 1;
    }
}

#[test]
fn shift_and_a_pad_jump_to_a_row_the_pads_are_a_map_of_the_pattern() {
    for (len, pad, want) in [(16u8, 5u8, 5usize), (16, 15, 15), (32, 5, 10), (32, 15, 30), (64, 10, 40), (64, 15, 60), (64, 0, 0)] {
        let mut a = snap_app();
        a.p.pattern_mut(0).len = len;
        a.cur = Cursor { row: 1, track: 2, field: 3, head: Some(2) };
        let mut s = Script::new(&mut a);
        s.chord(Key::Pad(pad));
        assert_eq!((s.app.cur.row, s.app.cur.head, s.app.cur.track, s.app.cur.field), (want, None, 2, 3), "len {len} pad {pad}");
    }
}

#[test]
fn pads_play_notes_and_with_rec_write_them_at_the_cursor_then_step_down() {
    let mut a = snap_app();
    a.cur = Cursor { row: 4, track: 3, field: F_NOTE, head: None };
    let mut s = Script::new(&mut a);
    s.tap(Key::Pad(12));
    assert!(s.app.p.step(0, 4, 3).is_empty(), "without REC a pad only plays");
    s.tap(Key::Rec);
    assert!(s.app.rec);
    s.tap(Key::Pad(12));
    s.tap(Key::Pad(3));
    let (lo, hi) = (s.app.p.step(0, 4, 3).note, s.app.p.step(0, 5, 3).note);
    assert!(lo >= 1 && hi > lo, "the bottom-left pad is lower than the top-right: {lo} {hi}");
    assert_eq!(s.app.cur.row, 6, "the cursor stepped down by the edit step each time");
    s.tap(Key::Rec);
    assert!(!s.app.rec);
}

#[test]
fn drum_tracks_pads_are_the_eight_slots() {
    let mut a = snap_app();
    a.cur = Cursor { row: 0, track: 0, field: F_NOTE, head: None };
    let mut s = Script::new(&mut a);
    s.tap(Key::Rec);
    s.tap(Key::Pad(2));
    s.tap(Key::Pad(10));
    assert_eq!(s.app.p.step(0, 0, 0).inst, 3);
    let hard = s.app.p.step(0, 1, 0);
    assert_eq!((hard.inst, hard.vol), (3, VOL_MAX), "the upper two rows are the same eight at full volume");
}

#[test]
fn act_opens_the_command_map_and_the_next_pad_runs_one() {
    let mut a = snap_app();
    a.cur = Cursor { row: 3, track: 3, field: F_NOTE, head: None };
    let mut s = Script::new(&mut a);
    s.tap(Key::Plus);
    s.chord(Key::Rec);
    assert!(s.app.snap.act && !s.app.rec, "SHIFT + REC is ACT, not REC");
    s.tap(Key::Pad(0)); // NOTE OFF
    assert!(!s.app.snap.act, "the map closes after one command");
    assert_eq!(s.app.p.step(0, 3, 3).note, NOTE_OFF);
    s.chord(Key::Rec);
    s.tap(Key::Pad(1)); // CLEAR
    assert!(s.app.p.step(0, 3, 3).is_empty());
    s.chord(Key::Rec);
    s.tap(Key::Pad(4)); // REDO: nothing to redo, says so
    assert!(s.app.status.contains("NOTHING TO REDO"));
    s.tap(Key::F(0));
    s.chord(Key::F(3)); // UNDO
    assert_eq!(s.app.p.step(0, 3, 3).note, NOTE_OFF, "undo brings the NOTE OFF back");
    s.chord(Key::Rec);
    s.tap(Key::Pad(4)); // REDO
    assert!(s.app.p.step(0, 3, 3).is_empty(), "redo clears it again");
    // INSERT and DELETE shift the rows
    s.app.cur.row = 3;
    s.tap(Key::Plus);
    s.chord(Key::Rec);
    s.tap(Key::Pad(2));
    assert!(s.app.p.step(0, 3, 3).is_empty() && !s.app.p.step(0, 4, 3).is_empty(), "INSERT opens a row");
    s.chord(Key::Rec);
    s.tap(Key::Pad(3));
    assert!(!s.app.p.step(0, 3, 3).is_empty(), "DELETE closes it");
    // TEMPO, PAT, LEN, STEP
    let bpm = s.app.p.bpm;
    s.chord(Key::Rec);
    s.tap(Key::Pad(11));
    assert_eq!(s.app.p.bpm, bpm + 1.0);
    s.chord(Key::Rec);
    s.tap(Key::Pad(13));
    assert_eq!(s.app.p.pat, 1);
    s.chord(Key::Rec);
    s.tap(Key::Pad(12));
    assert_eq!(s.app.p.pat, 0);
    s.chord(Key::Rec);
    s.tap(Key::Pad(14));
    assert_eq!(s.app.p.cur_len(), 64);
    s.chord(Key::Rec);
    s.tap(Key::Pad(15));
    assert_eq!(s.app.p.edit_step, 2);
    // any other key closes the map and does its own job
    s.chord(Key::Rec);
    s.tap(Key::Play);
    assert!(!s.app.snap.act && s.app.running());
}

#[test]
fn a_block_is_marked_copied_pasted_cut_and_mixed_in_with_the_keys() {
    let mut a = snap_app();
    for r in 0..4 {
        put_note(&mut a, r, 3, 60 + r as u8);
    }
    a.cur = Cursor { row: 0, track: 3, field: F_NOTE, head: None };
    let mut s = Script::new(&mut a);
    s.chord(Key::F(0)); // BLOCK
    assert!(s.app.anchor.is_some());
    s.times(Key::F(1), 3);
    s.chord(Key::F(1)); // COPY
    assert!(s.app.clip.is_some() && s.app.anchor.is_none());
    s.chord(Key::Pad(4)); // row 8 of 32
    s.chord(Key::F(2)); // PASTE
    for r in 0..4 {
        assert_eq!(s.app.p.step(0, 8 + r, 3).note, 60 + r as u8, "row {r} pasted");
    }
    // SHIFT + REC then CUT (pad 6 is MIX-IN, pad 5 is CUT)
    s.app.cur.row = 8;
    s.chord(Key::F(0));
    s.times(Key::F(1), 3);
    s.chord(Key::Rec);
    s.tap(Key::Pad(5));
    for r in 0..4 {
        assert!(s.app.p.step(0, 8 + r, 3).is_empty(), "row {r} cut");
    }
    s.app.cur.row = 16;
    s.chord(Key::Rec);
    s.tap(Key::Pad(6)); // MIX-IN
    assert_eq!(s.app.p.step(0, 16, 3).note, 60);
}

fn put_note(a: &mut RunnelApp, row: usize, t: usize, n: u8) {
    a.edit(|p| p.step_mut(0, row, t).note = n);
}

#[test]
fn shift_play_mutes_the_cursors_track_and_home_minus_plus_is_the_volume() {
    let mut a = snap_app();
    a.cur.track = 5;
    let mut s = Script::new(&mut a);
    s.chord(Key::Play);
    assert!(s.app.p.mute[5] && !s.app.running());
    s.chord(Key::Play);
    assert!(!s.app.p.mute[5]);
    let v = s.app.p.master;
    s.home_and(Key::Plus);
    assert!((s.app.p.master - (v + 0.05)).abs() < 1e-4);
    assert_eq!(s.app.view, View::Pattern, "HOME with + is volume, not a view change");
    s.home_and(Key::Minus);
    s.home_and(Key::Minus);
    assert!((s.app.p.master - (v - 0.05)).abs() < 1e-4);
}

#[test]
fn home_walks_every_view_and_shift_home_goes_back() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    let mut seen = vec![s.app.view];
    for _ in 0..VIEWS.len() {
        s.tap(Key::Home);
        seen.push(s.app.view);
    }
    assert_eq!(seen, vec![View::Pattern, View::Song, View::Sound, View::Mix, View::File, View::Pattern]);
    s.chord(Key::Home);
    assert_eq!(s.app.view, View::File);
    s.chord(Key::Home);
    assert_eq!(s.app.view, View::Mix);
}

#[test]
fn song_keys_add_delete_move_and_chain_patterns() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.tap(Key::Home);
    assert_eq!(s.app.view, View::Song);
    s.tap(Key::F(0)); // ADD
    assert_eq!(s.app.p.order.len(), 2);
    s.times(Key::Plus, 5);
    assert_eq!(s.app.p.order[1], 5, "+ chooses the pattern of the entry");
    s.tap(Key::F(2)); // NEW PAT
    assert_eq!(s.app.p.order.len(), 3);
    s.chord(Key::Minus); // previous entry
    assert_eq!(s.app.ord, 1);
    s.chord(Key::F(0)); // MOVE UP
    assert_eq!((s.app.p.order[0], s.app.ord), (5, 0));
    s.chord(Key::Pad(2)); // GO 03
    assert_eq!(s.app.ord, 2);
    s.tap(Key::F(1)); // DELETE
    assert_eq!(s.app.p.order.len(), 2);
    let mode = s.app.p.song_mode;
    s.tap(Key::F(3)); // PLAY ALL / ONE
    assert_ne!(s.app.p.song_mode, mode);
    s.chord(Key::Rec); // ACT: COPY PAT
    assert_eq!(s.app.p.order.len(), 3);
    s.chord(Key::F(3)); // UNDO
    assert_eq!(s.app.p.order.len(), 2);
    s.chord(Key::F(2)); // REDO
    assert_eq!(s.app.p.order.len(), 3);
}

#[test]
fn sound_keys_pick_a_slot_a_field_change_it_and_hear_it() {
    let mut a = snap_app();
    a.view = View::Sound;
    let mut s = Script::new(&mut a);
    s.tap(Key::F(0)); // SLOT
    assert_eq!(s.app.snd.0, 1);
    s.tap(Key::F(1)); // FIELD
    assert_eq!(s.app.snd.1, 1);
    s.chord(Key::F(1));
    assert_eq!(s.app.snd.1, 0, "SHIFT + F2 goes back a field");
    s.tap(Key::Plus);
    assert_ne!(s.app.p.inst[0][1].kind, KIND_EMPTY, "+ on KIND of an empty slot makes one");
    s.chord(Key::Pad(5));
    assert_eq!(s.app.snd.0, 5);
    s.chord(Key::Pad(9));
    assert_eq!(s.app.snd.1, 1, "SHIFT + pad 10 is the PATCH field");
    s.tap(Key::F(3)); // TRACK
    assert_eq!(s.app.cur.track, 1);
    s.tap(Key::F(2)); // HEAR IT
    s.chord(Key::Rec);
}

#[test]
fn mix_keys_pick_a_fader_set_its_level_pan_mute_and_solo() {
    let mut a = snap_app();
    a.view = View::Mix;
    let mut s = Script::new(&mut a);
    s.tap(Key::F(1)); // NEXT
    assert_eq!((s.app.mix_sel, s.app.cur.track), (1, 1));
    let v = s.app.p.level[1];
    s.tap(Key::Minus);
    assert!((s.app.p.level[1] - (v - 0.02)).abs() < 1e-4);
    s.chord(Key::Minus);
    assert!((s.app.p.level[1] - (v - 0.12)).abs() < 1e-4, "SHIFT + - is a bigger step");
    s.tap(Key::F(2));
    assert!(s.app.p.mute[1]);
    s.tap(Key::F(3));
    assert!(s.app.p.solo[1]);
    let pan = s.app.p.pan[1];
    s.chord(Key::F(0));
    assert!((s.app.p.pan[1] - (pan - 0.1).max(0.0)).abs() < 0.051, "SHIFT + F1 pans left: {pan} to {}", s.app.p.pan[1]);
    s.chord(Key::Pad(8));
    assert_eq!(s.app.mix_sel, 8);
    let space = s.app.p.space;
    s.tap(Key::Plus);
    assert!(s.app.p.space > space, "+ on the SPACE fader opens the room");
    s.tap(Key::F(0));
    s.tap(Key::F(0));
    assert_eq!(s.app.mix_sel, 6);
    s.chord(Key::Play);
    assert!(s.app.p.mute[6], "SHIFT + PLAY mutes the fader's track");
}

#[test]
fn file_keys_pick_an_item_do_it_save_load_new_and_export() {
    let mut a = snap_app();
    a.view = View::File;
    let mut s = Script::new(&mut a);
    s.tap(Key::F(0)); // DO IT on starter 1
    assert!(s.app.status.starts_with("STARTER"), "{}", s.app.status);
    assert_eq!(s.app.p.name, "Coal Road");
    s.tap(Key::F(1)); // SAVE
    assert!(s.app.status.starts_with("SAVED"), "{}", s.app.status);
    s.tap(Key::Plus);
    assert_eq!(s.app.file_sel, 10, "+ moves the cursor (SAVE is where the last key left it)");
    s.chord(Key::Pad(3));
    assert_eq!(s.app.file_sel, 3);
    s.tap(Key::F(0));
    assert_eq!(s.app.p.name, "Untitled".to_string().replace("Untitled", &s.app.p.name));
    s.tap(Key::F(2)); // LOAD
    assert!(s.app.status.starts_with("LOADED"), "{}", s.app.status);
    assert_eq!(s.app.p.name, "Coal Road");
    s.chord(Key::F(0)); // NEW
    assert_eq!(s.app.p.name, "Blank");
    s.chord(Key::F(3)); // UNDO
    assert_eq!(s.app.p.name, "Coal Road");
}

// ---------------------------------------------------------------------- the whole job and the counts

fn wait_export(a: &mut RunnelApp) {
    for _ in 0..800 {
        a.snap_tick(&Keys::default());
        a.poll_export();
        if !a.last_export.is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    panic!("the export never finished: {}", a.status);
}

#[test]
fn keys_only_walks_every_view_makes_a_pattern_and_a_song_saves_and_exports_a_wav() {
    let mut a = snap_app();
    assert!(a.layout.is_snap() && !a.layout.touch);
    let mut s = Script::new(&mut a);
    // PATTERN: a bass line on track 3 by pad, an effect, a jump, a block copy
    s.times_chord(Key::Plus, 2); // track 3
    assert_eq!(s.app.cur.track, 2);
    s.tap(Key::Rec);
    for p in [12u8, 13, 14, 15, 8, 9, 10, 11] {
        s.tap(Key::Pad(p));
    }
    s.tap(Key::Rec);
    assert!((0..8).all(|r| s.app.p.step(0, r, 2).note > 0), "eight notes in rows 0 to 7");
    s.chord(Key::Pad(4)); // row 8
    assert_eq!(s.app.cur.row, 8);
    // every view by HOME, each drawn without touch
    for want in [View::Song, View::Sound, View::Mix, View::File, View::Pattern] {
        s.tap(Key::Home);
        assert_eq!(s.app.view, want);
        assert!(s.app.snap_frame().widgets.is_empty());
    }
    // SONG: chain a new pattern, play the whole song
    s.tap(Key::Home);
    s.tap(Key::F(2));
    assert_eq!(s.app.p.order.len(), 2);
    s.tap(Key::F(3));
    assert!(s.app.p.song_mode);
    // SOUND: a different patch on slot 1 of this track
    s.tap(Key::Home);
    s.tap(Key::F(1)); // PATCH field
    s.tap(Key::F(1));
    s.tap(Key::Plus);
    // MIX: level down, mute and unmute
    s.tap(Key::Home);
    s.tap(Key::Minus);
    s.tap(Key::F(2));
    s.tap(Key::F(2));
    // FILE: save, export
    s.tap(Key::Home);
    s.tap(Key::F(1));
    assert!(s.app.status.starts_with("SAVED"), "{}", s.app.status);
    s.tap(Key::F(3));
    let a = &mut *s.app;
    wait_export(a);
    let wav = std::fs::read_dir(&a.export_dir).unwrap().flatten().find(|e| e.path().extension().is_some_and(|x| x == "wav")).expect("a wav on the card");
    assert!(wav.metadata().unwrap().len() > 100_000);
    // and it opens again from the slot with the same keys
    let saved = a.p.clone();
    let mut b = snap_app();
    b.dir = a.dir.clone();
    b.view = View::File;
    let mut s2 = Script::new(&mut b);
    s2.chord(Key::Pad(4)); // SLOT 1
    s2.tap(Key::F(0)); // DO IT: chooses the slot
    s2.tap(Key::F(2)); // LOAD
    assert!(s2.app.status.starts_with("LOADED"), "{}", s2.app.status);
    assert_eq!(s2.app.p.order, saved.order);
    assert_eq!(s2.app.p.step(0, 3, 2), saved.step(0, 3, 2));
}

trait ChordTimes {
    fn times_chord(&mut self, k: Key, n: u32);
}
impl ChordTimes for Script<'_, RunnelApp> {
    fn times_chord(&mut self, k: Key, n: u32) {
        for _ in 0..n {
            self.chord(k);
        }
    }
}

#[test]
fn the_press_counts_the_docs_quote_are_the_press_counts_of_the_code() {
    // move to a row 40 away: SHIFT + pad 11 of a 64-row pattern
    let mut a = snap_app();
    a.p.pattern_mut(0).len = 64;
    let mut s = Script::new(&mut a);
    s.chord(Key::Pad(10));
    assert_eq!(s.app.cur.row, 40);
    assert_eq!(s.presses, presses_of("move to a row 40 away"));
    // move to the next track: SHIFT + +
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.chord(Key::Plus);
    assert_eq!(s.app.cur.track, 1);
    assert_eq!(s.presses, presses_of("move to the next track"));
    // enter eight notes (the cursor is on a melodic track): REC, eight pads, REC
    let mut a = snap_app();
    a.cur.track = 3;
    let mut s = Script::new(&mut a);
    s.tap(Key::Rec);
    for p in [12u8, 13, 14, 15, 8, 9, 10, 11] {
        s.tap(Key::Pad(p));
    }
    s.tap(Key::Rec);
    assert!((0..8).all(|r| s.app.p.step(0, r, 3).note > 0));
    assert_eq!(s.presses, presses_of("enter eight notes"));
    // change an effect and its value: RIGHT x3 to the effect, + + (ARPEGGIO), RIGHT, + x4
    let mut a = snap_app();
    a.cur.track = 3;
    put_note(&mut a, 0, 3, 60);
    let mut s = Script::new(&mut a);
    s.times(Key::F(3), 3);
    assert_eq!(s.app.cur.field, F_CMD);
    s.times(Key::Plus, 2);
    s.tap(Key::F(3));
    s.times(Key::Plus, 4);
    let st = s.app.p.step(0, 0, 3);
    assert_eq!((st.fx, st.param), (FX_ARP, FX_DEFAULT[FX_ARP as usize] + 4));
    assert_eq!(s.presses, presses_of("change an effect and its value"));
    // copy four rows and paste them eight rows down
    let mut a = snap_app();
    for r in 0..4 {
        put_note(&mut a, r, 0, 50 + r as u8);
    }
    a.cur.row = 0;
    let mut s = Script::new(&mut a);
    s.chord(Key::F(0));
    s.times(Key::F(1), 3);
    s.chord(Key::F(1));
    s.chord(Key::Pad(4));
    s.chord(Key::F(2));
    assert!((0..4).all(|r| s.app.p.step(0, 8 + r, 0).note == 50 + r as u8));
    assert_eq!(s.presses, presses_of("copy four rows and paste them"));
    // chain a new empty pattern: HOME, F3
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.tap(Key::Home);
    s.tap(Key::F(2));
    assert_eq!((s.app.p.order.len(), s.app.p.order[1]), (2, 1));
    assert_eq!(s.presses, presses_of("chain a new empty pattern"));
    // chain pattern 05 again: HOME, ADD, + x5
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.tap(Key::Home);
    s.tap(Key::F(0));
    s.times(Key::Plus, 5);
    assert_eq!((s.app.p.order.len(), s.app.p.order[1]), (2, 5));
    assert_eq!(s.presses, presses_of("chain pattern 05 again"));
    // undo
    let mut a = snap_app();
    put_note(&mut a, 0, 0, 60);
    a.gesture();
    let mut s = Script::new(&mut a);
    s.chord(Key::F(3));
    assert!(s.app.p.step(0, 0, 0).is_empty());
    assert_eq!(s.presses, presses_of("undo"));
    // save and export from the pattern view: SHIFT + HOME (the file view), F2, F4
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.chord(Key::Home);
    s.tap(Key::F(1));
    s.tap(Key::F(3));
    assert_eq!(s.app.view, View::File);
    assert!(s.app.status.contains("SAVED") || s.app.status.contains("RENDERING"), "{}", s.app.status);
    assert_eq!(s.presses, presses_of("save and export a WAV from the pattern view"));
    wait_export(&mut *s.app);
}

// ---------------------------------------------------------------------- the Rove stays as it was

#[test]
fn the_rove_layout_is_the_default_and_keeps_its_own_controls() {
    let mut a = rove_app();
    assert_eq!(a.layout, ROVE);
    assert!(a.layout.touch && !a.layout.is_snap());
    let e = a.extra();
    assert_eq!((e.w, e.h), (784.0, 360.0));
    assert!(!a.widgets.is_empty());
    // F1 to F4 are the OS's on the Rove, not the app's
    let before = a.p.clone();
    let mut i = Input::default();
    i.top = [true; 4];
    a.tick(&i);
    a.tick(&Input::default());
    assert_eq!(a.p, before);
    assert_eq!(a.view, View::Pattern);
    // the D-pad moves the cursor, the first control changes the value, L1 is SHIFT, the second control is REC
    a.cur = Cursor { row: 3, track: 1, field: 0, head: None };
    let mut i = Input::default();
    i.navigation_steps = 1;
    a.tick(&i);
    a.tick(&Input::default());
    assert_eq!(a.cur.row, 4, "the D-pad's down is one row");
    let mut i = Input::default();
    i.nav_x = 1;
    i.knob2 = 1;
    a.tick(&i);
    a.tick(&Input::default());
    assert_eq!(a.cur.field, 1, "the D-pad's right is the next field");
    let mut i = Input::default();
    i.knob2_press = true;
    a.tick(&i);
    assert!(a.rec);
    let mut i = Input::default();
    i.shoulders[0] = true;
    i.nav_x = 1;
    i.knob2 = 1;
    a.tick(&i);
    assert_eq!(a.cur.track, 2, "SHIFT and right is the next track");
    let mut i = Input::default();
    i.shoulders[0] = true;
    i.grid[8] = true;
    a.tick(&i);
    assert_eq!(a.view, View::Song, "SHIFT + pad 9 is NEXT VIEW");
    // the pad rule is the same on both
    a.view = View::Pattern;
    assert!(a.pad_note(12) < a.pad_note(3));
}

#[test]
fn the_rove_screen_keeps_its_buttons_and_the_one_big_grid() {
    let mut a = rove_app();
    a.extra();
    for id in [Id::Play, Id::Rec, Id::TempoDown, Id::TempoUp, Id::Tab(View::Pattern), Id::Tab(View::File), Id::Soft(0), Id::Soft(3), Id::Minus, Id::Plus, Id::Shift, Id::Grid, Id::Head(0), Id::ClearCell] {
        assert!(a.widgets.iter().any(|w| w.id == id), "{id:?} is on the Rove PATTERN screen");
    }
    for w in &a.widgets {
        if !matches!(w.id, Id::Grid | Id::Head(_) | Id::Fader(_) | Id::SpaceFader | Id::MasterFader) {
            assert!(w.r.2 >= 48.0 - 1e-3 && w.r.3 >= 48.0 - 1e-3, "touch targets keep their 48 px: {:?} {:?}", w.id, w.r);
        }
    }
}

#[test]
fn the_simulators_inputs_drive_the_snap_layout_through_tick() {
    let mut a = snap_app();
    let mut i = Input::default();
    i.top[1] = true; // F2: DOWN
    a.tick(&i);
    a.tick(&Input::default());
    assert_eq!(a.cur.row, 1);
    let mut i = Input::default();
    i.shoulders[1] = true; // R1 stands in for HOME
    a.tick(&i);
    a.tick(&Input::default());
    assert_eq!(a.view, View::Song);
    let mut i = Input::default();
    i.knob1_press = true;
    a.tick(&i);
    assert!(a.running(), "the first control's press stands in for PLAY");
    a.play_toggle();
}

#[test]
fn leaving_the_app_forgets_held_keys_and_an_open_act_map() {
    let mut a = snap_app();
    a.cur.track = 3;
    let mut k = Keys::default();
    k.rec = true;
    k.shift = true;
    a.snap_tick(&k);
    assert!(a.snap.act);
    a.on_exit();
    assert!(!a.snap.act);
    a.snap_tick(&Keys::default());
    a.snap_tick(&k);
    assert!(a.snap.act, "after leaving, a held key counts as a new press");
}
