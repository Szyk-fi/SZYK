//! Cairn on the SNAP: the keys, the compact screens, the key-press counts, and the Rove staying as it was.

use super::snap::{FILE_ITEMS, MIX_COLS, SETUP_ROWS};
use super::*;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::snap_input::{Key, Keys, Script, SnapApp, CHAR_W, FKEY_CHARS, LINE_CHARS};

static DIRS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn snap_app() -> CairnApp {
    crate::test_rng::isolate();
    let mut a = CairnApp::new(Clock::shared(), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    a.dir = std::env::temp_dir().join(format!("cairn-snap-test-{}-{}", std::process::id(), DIRS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    a.export_dir = a.dir.join("exports");
    a.layout = SNAP;
    a
}

/// The key-press counts the docs quote: each is checked here, so the docs cannot drift from the code.
pub const PRESS_COUNTS: [(&str, u32); 8] = [
    ("hear the loop", 1),
    ("a new idea for BASS", 3),
    ("one step on the snare row", 2),
    ("record eight notes", 10),
    ("build a song and hear it", 1),
    ("change the key", 4),
    ("save to a slot", 3),
    ("export a WAV", 3),
];

trait HomeBack {
    fn times_chord_home(&mut self, n: u32);
}
impl<A: SnapApp> HomeBack for Script<'_, A> {
    fn times_chord_home(&mut self, n: u32) {
        for _ in 0..n {
            self.chord(Key::Home);
        }
    }
}

fn presses_of(name: &str) -> u32 {
    PRESS_COUNTS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c).unwrap()
}

// ---------------------------------------------------------------------- the screens

fn check_frame(a: &mut CairnApp, what: &str) {
    let f = a.snap_frame();
    assert!(f.widgets.is_empty(), "{what}: the SNAP has no touch, so no touch zones");
    for c in &f.cells {
        assert!(c.x >= 0.0 && c.y >= 0.0 && c.x + c.w <= 320.5 && c.y + c.h <= 240.5, "{what}: outside 320x240: {:?} {} {} {} {}", c.text, c.x, c.y, c.w, c.h);
        if !c.text.is_empty() {
            assert!(c.size >= 14.0, "{what}: text under 14 px: {:?}", c.text);
            assert!(c.text.chars().count() as f32 * CHAR_W <= c.w + 1.0, "{what}: text wider than its cell: {:?} in {}", c.text, c.w);
            assert!(c.y + c.h <= 240.5);
        }
    }
    // the four soft-key labels: four cells across the bottom, each 78 wide
    let strip: Vec<_> = f.cells.iter().filter(|c| c.y >= 219.5 && c.h <= 20.5).collect();
    assert_eq!(strip.len(), 4, "{what}: four soft-key cells across the screen");
    for (i, c) in strip.iter().enumerate() {
        assert!((c.x - (i as f32 * 80.0 + 1.0)).abs() < 0.01 && (c.w - 78.0).abs() < 0.01, "{what}: soft key {i} cell {} {}", c.x, c.w);
        assert!(c.text.chars().count() <= FKEY_CHARS, "{what}: label {:?} too long", c.text);
    }
    let e = a.extra();
    assert_eq!((e.w, e.h), (320.0, 240.0), "{what}");
}

#[test]
fn every_compact_view_fits_320_by_240_with_14_px_text_and_four_soft_keys() {
    let mut a = snap_app();
    for v in VIEWS {
        a.set_view(v);
        for shift in [false, true] {
            a.snap.shift = shift;
            for track in 0..TRACKS {
                a.select_track(track);
                for rec in [false, true] {
                    a.rec = rec;
                    a.snap.keys_mode = rec;
                    check_frame(&mut a, &format!("{} shift {shift} track {track} rec {rec}", v.name()));
                }
            }
        }
        a.snap.shift = false;
    }
}

#[test]
fn the_screens_fit_in_every_state_a_player_can_reach() {
    let mut a = snap_app();
    // a built song with many blocks, a full second page, every file slot named, a status that is too long
    a.press(Id::Build);
    for _ in 0..12 {
        a.press(Id::AddBlock);
    }
    a.say("TAP NEW AGAIN TO START OVER. UNDO BRINGS BACK THE LAST PROJECT. AND SOME MORE WORDS HERE");
    a.p.name = "A VERY LONG PROJECT NAME INDEED".into();
    for s in 0..files::SLOTS {
        a.slot_names[s] = Some("A LONG SLOT NAME THAT GOES ON".into());
    }
    a.last_export = "/Users/someone/some/very/deep/folder/exports/a-long-name.wav 0:32".into();
    for v in VIEWS {
        a.set_view(v);
        for sel in 0..FILE_ITEMS {
            a.snap.file_sel = sel;
            a.snap.mix_sel = sel % MIX_COLS;
            a.snap.setup_row = sel % SETUP_ROWS;
            a.sel_block = sel.min(a.p.blocks.len() - 1);
            a.snap.song_page = sel % 2;
            for shift in [false, true] {
                a.snap.shift = shift;
                check_frame(&mut a, &format!("{} item {sel} shift {shift}", v.name()));
            }
        }
    }
}

#[test]
fn every_hint_label_and_legend_entry_fits() {
    let mut a = snap_app();
    for v in VIEWS {
        a.set_view(v);
        for keys in [false, true] {
            a.snap.keys_mode = keys;
            for rec in [false, true] {
                a.rec = rec;
                let (h1, h2) = a.snap_hint();
                assert!(h1.chars().count() <= LINE_CHARS && h2.chars().count() <= LINE_CHARS, "{}: {h1:?} / {h2:?}", v.name());
            }
            for shift in [false, true] {
                for l in a.snap_fkeys(shift) {
                    assert!(l.chars().count() <= FKEY_CHARS, "{} {l:?}", v.name());
                }
            }
        }
        for l in a.snap_legend() {
            assert!(l.chars().count() <= 9, "{} legend {l:?}", v.name());
        }
    }
}

#[test]
fn the_always_visible_row_shows_play_rec_and_the_tempo_in_every_view() {
    let mut a = snap_app();
    for v in VIEWS {
        a.set_view(v);
        let f = a.snap_frame();
        let at = |t: &str| f.cells.iter().any(|c| c.y < 1.0 && c.text == t);
        assert!(at("STOP") && at("REC") && at(&format!("{:.0} BPM", a.p.bpm)), "{}", v.name());
    }
    a.set_view(View::Loop);
    a.play_toggle();
    a.rec = true;
    let f = a.snap_frame();
    assert!(f.cells.iter().any(|c| c.text == "PLAY" && c.fill.k == 2), "playing is lit");
    assert!(f.cells.iter().any(|c| c.text == "REC" && c.fill.k == 4), "REC armed is red");
}

#[test]
fn the_screen_says_what_the_shifted_pads_and_keys_do() {
    let mut a = snap_app();
    a.snap.shift = true;
    let f = a.snap_frame();
    assert!(f.cells.iter().any(|c| c.text == "SHIFT + PAD"));
    assert!(f.cells.iter().any(|c| c.text == "PLUCK"), "the legend names the tracks");
    assert!(f.cells.iter().any(|c| c.y >= 219.5 && c.text == "CLEAR"), "the soft keys show their SHIFT names");
    a.snap.shift = false;
    let f = a.snap_frame();
    assert!(!f.cells.iter().any(|c| c.text == "SHIFT + PAD"));
    assert!(f.cells.iter().any(|c| c.y >= 219.5 && c.text == "IDEA"));
}

// ---------------------------------------------------------------------- the keys

fn steps_on(a: &CairnApp, t: usize) -> usize {
    a.p.clip(a.p.scene as usize, t).cells.iter().take(16).filter(|c| c.lanes() != 0 || c.degrees().next().is_some()).count()
}

#[test]
fn a_pad_is_a_step_and_minus_plus_pick_the_row() {
    let mut a = snap_app();
    a.select_track(0);
    a.edit(|p| *p.clip_mut(0, 0) = Clip::default());
    let mut s = Script::new(&mut a);
    s.tap(Key::Pad(5)); // top lane (KICK), step 6
    assert!(s.app.p.clip(0, 0).cells[5].lanes() & 1 == 1, "pad 6 is step 6 on the KICK row");
    s.tap(Key::Minus); // down to SNARE
    s.tap(Key::Pad(0));
    assert!(s.app.p.clip(0, 0).cells[0].lanes() >> 1 & 1 == 1, "-: the row below");
    s.tap(Key::Plus);
    s.tap(Key::Plus);
    assert_eq!(s.app.snap_row_from_top(), 0, "+ goes up and stops at the top");
    s.tap(Key::Pad(5));
    assert!(s.app.p.clip(0, 0).cells[5].lanes() & 1 == 0, "a second press takes the step away");
    // steps are in reading order, not ranked: the top-left pad is step 1
    s.tap(Key::Pad(0));
    s.tap(Key::Pad(15));
    assert!(s.app.p.clip(0, 0).cells[0].lanes() & 1 == 1 && s.app.p.clip(0, 0).cells[15].lanes() & 1 == 1);
}

#[test]
fn on_a_melodic_track_minus_plus_scroll_the_notes_and_pads_write_the_row_you_see() {
    let mut a = snap_app();
    a.snap_select_track(4);
    a.edit(|p| *p.clip_mut(0, 4) = Clip::default());
    let base = a.snap.deg;
    let mut s = Script::new(&mut a);
    s.tap(Key::Pad(2));
    assert!(s.app.p.clip(0, 4).cells[2].has_degree(base), "the first press lands on the lowest note of the window");
    s.times(Key::Plus, 6);
    assert_eq!(s.app.snap.deg, base + 6);
    assert!(s.app.row_off[4] > base - 1, "the window followed the cursor up");
    assert_eq!(s.app.snap_row_from_top(), 0, "the cursor is at the top row of what is on screen");
    s.tap(Key::Pad(3));
    assert!(s.app.p.clip(0, 4).cells[3].has_degree(base + 6));
    s.times(Key::Minus, 20);
    assert!(s.app.snap.deg >= DEG_MIN);
    assert!(s.app.snap.deg <= s.app.row_off[4] + 3);
}

#[test]
fn soft_keys_do_what_they_say_and_shift_shows_the_second_row() {
    let mut a = snap_app();
    let before = serde_json::to_string(&a.p).unwrap();
    let mut s = Script::new(&mut a);
    s.tap(Key::F(1)); // TRACK
    assert_eq!(s.app.track, 1);
    s.tap(Key::F(1));
    s.tap(Key::F(0)); // IDEA on PERC? track 2 is BASS
    assert_eq!(s.app.track, 2);
    assert_ne!(serde_json::to_string(&s.app.p).unwrap(), before, "IDEA wrote a part");
    s.tap(Key::F(2)); // UNDO
    s.chord(Key::F(2)); // REDO
    assert!(!s.app.can_redo(), "REDO took it back");
    s.chord(Key::F(0)); // CLEAR
    assert!(s.app.p.clip(0, 2).is_empty(), "SHIFT + F1 clears the track");
    s.tap(Key::F(2));
    assert!(!s.app.p.clip(0, 2).is_empty(), "UNDO brings it back");
    s.chord(Key::F(3)); // KEYS
    assert!(s.app.snap.keys_mode);
    s.chord(Key::F(3));
    assert!(!s.app.snap.keys_mode, "the same key goes back");
}

#[test]
fn shift_and_a_pad_select_a_track_by_name_and_the_other_chords_work() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    for t in 0..TRACKS {
        s.chord(Key::Pad(t as u8));
        assert_eq!(s.app.track, t, "SHIFT + pad {} is {}", t + 1, TRACK_NAMES[t]);
    }
    let bpm = s.app.p.bpm;
    s.chord(Key::Plus);
    assert_eq!(s.app.p.bpm, bpm + 1.0, "SHIFT + + is tempo up");
    s.chord(Key::Minus);
    s.chord(Key::Minus);
    assert_eq!(s.app.p.bpm, bpm - 1.0);
    let vol = s.app.p.macros[3];
    s.home_and(Key::Minus);
    assert!((s.app.p.macros[3] - (vol - 0.05)).abs() < 1e-4, "HOME + - is the volume");
    let t = s.app.track;
    s.chord(Key::Play);
    assert!(s.app.p.mute[t], "SHIFT + PLAY mutes the track");
    s.chord(Key::Play);
    assert!(!s.app.p.mute[t]);
    assert!(!s.app.running(), "SHIFT + PLAY is not PLAY");
    s.tap(Key::Play);
    assert!(s.app.running());
    s.tap(Key::Play);
    assert!(!s.app.running());
    // SHIFT + REC is the view's main job: on LOOP, a new idea
    let seed = s.app.p.seed;
    s.chord(Key::Rec);
    assert_eq!(s.app.p.seed, seed.wrapping_add(1));
    assert!(!s.app.rec, "SHIFT + REC is not REC");
}

#[test]
fn rec_makes_the_pads_play_notes_and_the_bottom_left_pad_is_the_lowest() {
    let mut a = snap_app();
    a.snap_select_track(4);
    let mut s = Script::new(&mut a);
    s.tap(Key::Rec);
    assert!(s.app.rec && s.app.snap.keys_mode, "REC: the pads play notes");
    s.tap(Key::Pad(12)); // bottom left
    assert!(s.app.key_flash[0] > 0, "the bottom-left pad is the lowest key");
    s.tap(Key::Pad(3)); // top right
    assert!(s.app.key_flash[7] > 0, "the top-right pad is the highest key");
    s.tap(Key::Rec);
    assert!(!s.app.snap.keys_mode, "REC off: the pads are steps again");
}

#[test]
fn a_take_is_written_snapped_to_the_beat_and_undone_in_one_step() {
    let mut a = snap_app();
    a.snap_select_track(4);
    a.edit(|p| *p.clip_mut(0, 4) = Clip::default());
    a.gesture();
    let n = a.undo.len();
    let mut s = Script::new(&mut a);
    s.tap(Key::Play);
    s.tap(Key::Rec);
    for p in [12u8, 13, 14, 3] {
        s.tap(Key::Pad(p));
    }
    s.tap(Key::Rec);
    let written: usize = s.app.p.clip(0, 4).cells.iter().map(|c| c.degrees().count()).sum();
    assert!(written >= 1, "something was recorded: {written}");
    assert!(s.app.undo.len() <= n + 1, "one undo step for the whole take");
}

#[test]
fn home_walks_every_view_and_shift_home_walks_back() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    let mut seen = vec![s.app.view];
    for _ in 0..VIEWS.len() {
        s.tap(Key::Home);
        seen.push(s.app.view);
    }
    assert_eq!(seen, vec![View::Loop, View::Song, View::Mix, View::Setup, View::File, View::Loop]);
    s.chord(Key::Home);
    assert_eq!(s.app.view, View::File, "SHIFT + HOME goes back");
}

#[test]
fn song_keys_build_edit_and_play_the_blocks() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.tap(Key::Home); // SONG
    s.tap(Key::F(0)); // BUILD
    assert!(s.app.p.song_mode && s.app.p.blocks.len() >= 5);
    let n = s.app.p.blocks.len();
    s.tap(Key::Pad(2)); // block 3
    assert_eq!(s.app.sel_block, 2);
    let rep = s.app.p.blocks[2].repeats;
    s.tap(Key::Plus);
    assert_eq!(s.app.p.blocks[2].repeats, (rep + 1).min(8));
    s.tap(Key::F(2)); // COPY
    assert_eq!(s.app.p.blocks.len(), n + 1);
    s.tap(Key::F(3)); // DELETE
    assert_eq!(s.app.p.blocks.len(), n);
    let scene = s.app.p.blocks[s.app.sel_block].scene;
    s.chord(Key::Pad(((scene + 1) % 6) as u8));
    assert_eq!(s.app.p.blocks[s.app.sel_block].scene, (scene + 1) % 6, "SHIFT + pad sets the block's scene");
    s.chord(Key::F(0)); // PLAY LOOP / SONG
    assert!(!s.app.p.song_mode);
    s.chord(Key::F(0));
    assert!(s.app.p.song_mode);
    let at = s.app.sel_block;
    s.chord(Key::F(1)); // EARLIER
    assert_eq!(s.app.sel_block, at - 1);
    s.chord(Key::F(3)); // UNDO
}

#[test]
fn mix_keys_set_a_level_mute_and_solo() {
    let mut a = snap_app();
    a.set_view(View::Mix);
    let mut s = Script::new(&mut a);
    s.tap(Key::Pad(2));
    assert_eq!(s.app.snap.mix_sel, 2);
    let v = s.app.p.level[2];
    s.tap(Key::Minus);
    assert!((s.app.p.level[2] - (v - 0.05)).abs() < 1e-4);
    s.tap(Key::F(2));
    assert!(s.app.p.mute[2]);
    s.tap(Key::F(3));
    assert!(s.app.p.solo[2]);
    s.tap(Key::F(1)); // NEXT
    assert_eq!(s.app.snap.mix_sel, 3);
    s.times(Key::F(1), 7);
    assert_eq!(s.app.snap.mix_sel, 0, "NEXT wraps round all ten");
    s.times(Key::F(1), 6);
    s.tap(Key::Plus); // SPACE
    assert!(s.app.p.macros[0] > 0.0);
    s.chord(Key::Pad(3)); // SHIFT + pad 4: MUTE 4
    assert!(s.app.p.mute[3]);
    s.chord(Key::Pad(6)); // SOLO 1
    assert!(s.app.p.solo[0]);
}

#[test]
fn setup_keys_pick_key_scale_feel_and_length() {
    let mut a = snap_app();
    a.set_view(View::Setup);
    let mut s = Script::new(&mut a);
    s.tap(Key::Pad(12)); // bottom left: C
    assert_eq!(s.app.p.root, 0);
    s.tap(Key::Pad(15)); // bottom right: the fourth note up, D#
    assert_eq!(s.app.p.root, 3, "the key pads rise from the bottom left like a keyboard");
    s.tap(Key::Pad(3)); // top right: the twelfth, nothing beyond B... rank 15 is not a key
    assert_eq!(s.app.p.root, 3);
    s.tap(Key::Pad(8)); // rank 4: E
    assert_eq!(s.app.p.root, 4);
    let scale = s.app.p.scale;
    s.tap(Key::F(0)); // ROW: SCALE
    s.tap(Key::Plus);
    assert_eq!(s.app.p.scale, (scale + 1) % 6);
    assert_eq!(s.app.snap.setup_row, 1);
    s.tap(Key::F(0)); // FEEL
    let style = s.app.p.style;
    s.tap(Key::Plus);
    assert_eq!(s.app.p.style, (style + 1) % 6);
    s.tap(Key::F(0)); // LOOP
    s.tap(Key::Plus);
    assert_eq!(s.app.p.bars, 4);
    s.chord(Key::Pad(12));
    assert_eq!(s.app.p.bars, 1, "SHIFT + pad 13 is 1 BAR");
    s.chord(Key::Pad(0));
    assert_eq!(s.app.p.scale, 0, "SHIFT + pad 1 is the first scale");
    s.chord(Key::Pad(7));
    assert_eq!(s.app.p.style, 1, "SHIFT + pad 8 is the second feel");
    s.tap(Key::F(1)); // SURPRISE
    assert!(s.app.running(), "SURPRISE starts the music so it is heard");
}

// ---------------------------------------------------------------------- files, the whole job, the counts

fn wait_export(a: &mut CairnApp) {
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
fn keys_only_walks_every_view_makes_a_loop_and_a_song_saves_and_exports_a_wav() {
    let mut a = snap_app();
    assert!(a.layout.is_snap() && !a.layout.touch);
    let mut s = Script::new(&mut a);
    // LOOP: an idea for the bass, a few steps on the snare, a take on the lead
    s.chord(Key::Pad(2));
    assert_eq!(s.app.track, 2);
    s.tap(Key::F(0));
    assert!(!s.app.p.clip(0, 2).is_empty());
    s.chord(Key::Pad(0));
    s.chord(Key::F(0)); // CLEAR: the starter's beat goes, so the steps below are the ones that sound
    assert!(s.app.p.clip(0, 0).is_empty());
    s.tap(Key::Minus);
    for p in [4u8, 12] {
        s.tap(Key::Pad(p));
    }
    assert!(s.app.p.clip(0, 0).cells[4].lanes() >> 1 & 1 == 1);
    s.chord(Key::Pad(4));
    s.tap(Key::Rec);
    s.tap(Key::Pad(12));
    s.tap(Key::Rec);
    // every view, by HOME
    let mut views = vec![s.app.view];
    for _ in 0..4 {
        s.tap(Key::Home);
        views.push(s.app.view);
        let f = s.app.snap_frame();
        assert!(f.widgets.is_empty());
    }
    assert_eq!(views, vec![View::Loop, View::Song, View::Mix, View::Setup, View::File]);
    // SONG
    s.times_chord_home(3);
    assert_eq!(s.app.view, View::Song);
    s.tap(Key::F(0));
    assert!(s.app.p.song_mode && s.app.p.blocks.len() >= 5);
    // MIX
    s.tap(Key::Home);
    s.tap(Key::Pad(1));
    s.tap(Key::Minus);
    // FILE: save, then a WAV
    s.times_chord_home(3);
    assert_eq!(s.app.view, View::File);
    s.chord(Key::Pad(2)); // SHIFT + pad: SLOT 2
    s.tap(Key::F(1)); // SAVE
    assert!(s.app.status.starts_with("SAVED"), "{}", s.app.status);
    assert!(files::slot_name(&s.app.dir, 2).is_some());
    s.tap(Key::F(2)); // EXPORT
    let a = &mut *s.app;
    wait_export(a);
    let name = a.last_export.to_lowercase();
    assert!(name.contains(".wav"), "{name}");
    let wav = std::fs::read_dir(&a.export_dir).unwrap().flatten().find(|e| e.path().extension().is_some_and(|x| x == "wav")).expect("a wav file on the card");
    assert!(wav.metadata().unwrap().len() > 100_000);
    // and a fresh app loads it back from the slot with the same keys
    let saved = a.p.clone();
    let mut b = snap_app();
    b.dir = a.dir.clone();
    b.set_view(View::File);
    let mut s2 = Script::new(&mut b);
    s2.chord(Key::Pad(2));
    s2.tap(Key::F(0)); // OPEN loads the slot
    assert_eq!(s2.app.p.blocks.len(), saved.blocks.len());
    assert_eq!(s2.app.p.level, saved.level);
}

#[test]
fn the_press_counts_the_docs_quote_are_the_press_counts_of_the_code() {
    // hear the loop
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.tap(Key::Play);
    assert!(s.app.running());
    assert_eq!(s.presses, presses_of("hear the loop"));
    // a new idea for BASS: SHIFT + pad 3, F1
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.chord(Key::Pad(2));
    s.tap(Key::F(0));
    assert_eq!((s.app.track, s.presses), (2, presses_of("a new idea for BASS")));
    // one step on the snare row: -, pad
    let mut a = snap_app();
    a.edit(|p| *p.clip_mut(0, 0) = Clip::default());
    let mut s = Script::new(&mut a);
    s.tap(Key::Minus);
    s.tap(Key::Pad(4));
    assert!(s.app.p.clip(0, 0).cells[4].lanes() >> 1 & 1 == 1);
    assert_eq!(s.presses, presses_of("one step on the snare row"));
    // record eight notes: REC, eight pads, REC
    let mut a = snap_app();
    a.snap_select_track(4);
    let mut s = Script::new(&mut a);
    s.tap(Key::Play);
    s.presses = 0;
    s.tap(Key::Rec);
    for p in [12u8, 13, 14, 15, 8, 9, 10, 11] {
        s.tap(Key::Pad(p));
    }
    s.tap(Key::Rec);
    assert_eq!(s.presses, presses_of("record eight notes"));
    // build a song and hear it: F4 builds it, shows it and starts it
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.tap(Key::F(3));
    assert_eq!(s.app.view, View::Song);
    assert!(s.app.p.song_mode && s.app.running(), "one key and the song plays");
    assert_eq!(s.presses, presses_of("build a song and hear it"));
    // change the key: three HOME taps to SETUP, a pad
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.times(Key::Home, 3);
    s.tap(Key::Pad(8));
    assert_eq!((s.app.view, s.app.p.root, s.presses), (View::Setup, 4, presses_of("change the key")));
    // save: SHIFT + HOME (back to FILE), F2
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.chord(Key::Home);
    s.tap(Key::F(1));
    assert!(s.app.status.starts_with("SAVED"));
    assert_eq!(s.presses, presses_of("save to a slot"));
    // export a WAV: SHIFT + HOME, F3
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.chord(Key::Home);
    s.tap(Key::F(2));
    assert_eq!(s.presses, presses_of("export a WAV"));
    wait_export(&mut *s.app);
}

// ---------------------------------------------------------------------- the Rove stays as it was

#[test]
fn the_rove_layout_is_the_default_and_ignores_the_snap_keys() {
    let mut a = CairnApp::new(Clock::shared(), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    assert_eq!(a.layout, ROVE);
    assert!(a.layout.touch && !a.layout.is_snap());
    let e = a.extra();
    assert_eq!((e.w, e.h), (784.0, 360.0));
    assert!(!a.widgets.is_empty(), "the Rove screen has touch zones");
    // F1 to F4 belong to the OS on the Rove: an app never sees them as its own
    let before = serde_json::to_string(&a.p).unwrap();
    let mut i = Input::default();
    i.top = [true; 4];
    a.tick(&i);
    a.tick(&Input::default());
    assert_eq!(serde_json::to_string(&a.p).unwrap(), before);
    assert_eq!(a.view, View::Loop);
    // the old controls still do their old jobs: R1 steps the view, the first control sets the tempo, a pad plays a key
    let bpm = a.p.bpm;
    let mut i = Input::default();
    i.knob1 = 2;
    a.tick(&i);
    assert_eq!(a.p.bpm, bpm + 2.0);
    let mut i = Input::default();
    i.shoulder_press[1] = true;
    a.tick(&i);
    assert_eq!(a.view, View::Song);
    a.set_view(View::Loop);
    a.select_track(4);
    let mut i = Input::default();
    i.grid[12] = true;
    a.tick(&i);
    assert!(a.key_flash[0] > 0, "pad 13 still plays the lowest key");
}

#[test]
fn the_rove_screen_still_has_its_top_bar_tabs_and_grid() {
    let mut a = CairnApp::new(Clock::shared(), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    a.extra();
    for id in [Id::Play, Id::Rec, Id::TempoDown, Id::TempoUp, Id::Tab(View::Loop), Id::Tab(View::File), Id::Idea, Id::Cell(0, 0), Id::Cell(3, 15), Id::Pad(0)] {
        let n = a.widgets.iter().filter(|w| w.id == id).count();
        assert!(n >= 1, "{id:?} is on the Rove LOOP screen");
    }
    for w in &a.widgets {
        assert!(w.r.2 >= 44.0 || matches!(w.id, Id::Cell(..)), "touch targets keep their size: {:?} {:?}", w.id, w.r);
    }
}

#[test]
fn the_simulators_inputs_drive_the_snap_layout_through_tick() {
    let mut a = snap_app();
    let mut i = Input::default();
    i.top[0] = true; // F1: IDEA
    let seed = a.p.seed;
    a.tick(&i);
    a.tick(&Input::default());
    assert_eq!(a.p.seed, seed.wrapping_add(1));
    let step0 = a.p.clip(0, 0).cells[0].lanes() & 1;
    let mut i = Input::default();
    i.grid[0] = true;
    a.tick(&i);
    a.tick(&Input::default());
    assert_ne!(a.p.clip(0, 0).cells[0].lanes() & 1, step0, "pad 1 toggled step 1 of the KICK row");
    let mut i = Input::default();
    i.shoulders[1] = true; // HOME held
    a.tick(&i);
    a.tick(&Input::default());
    assert_eq!(a.view, View::Song, "R1 stands in for HOME in the simulator");
    let lights = a.grid_led_overlay();
    assert_eq!(lights.len(), 16);
}

#[test]
fn leaving_the_app_forgets_held_keys() {
    let mut a = snap_app();
    a.edit(|p| *p.clip_mut(0, 0) = Clip::default());
    let mut k = Keys::default();
    k.pads[3] = true;
    a.snap_tick(&k);
    assert!(a.p.clip(0, 0).cells[3].lanes() & 1 == 1, "the press made the step");
    a.snap_tick(&k);
    assert!(a.p.clip(0, 0).cells[3].lanes() & 1 == 1, "holding is not pressing again");
    a.on_exit();
    a.snap_tick(&k);
    assert!(a.p.clip(0, 0).cells[3].lanes() & 1 == 0, "after leaving, a held pad counts as a new press: nothing is stuck");
}
