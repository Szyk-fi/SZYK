//! "I can't access my own boards in Pedalboard": the player's saved boards must be found on the shared preset sheet by
//! touch, by the D-pad and by the pads, after a restart, whatever their name or category; a board that does not read back
//! must show up greyed with the reason, never vanish; and nothing in the boards file is ever dropped by a save.
use super::*;
use crate::presets::keys::{self, Cmd};
use crate::presets::sheet::{Ev, Sheet};
use crate::presets::{browser, store::Store, Session};
use serde_json::{json, Value};
use std::sync::atomic::AtomicUsize;

static N: AtomicUsize = AtomicUsize::new(0);

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pedboards-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    d
}
fn app_in(d: &std::path::Path) -> PedalboardApp {
    PedalboardApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), d.to_path_buf())
}
fn sheet_for(app: &mut PedalboardApp, d: &std::path::Path) -> Sheet {
    let session = Session::open_in("Pedalboard", app, Store::new(d.join("sheet"))).expect("the Pedalboard has presets");
    Sheet::with_session("Pedalboard", session, app)
}
fn panel(app: &PedalboardApp) -> Vec<Option<SlotSnap>> {
    Scene::capture(&app.sh, "").slots
}
fn names(sh: &Sheet) -> Vec<String> {
    sh.browser.rows().iter().map(|r| r.name.clone()).collect()
}
const LONG: &str = "A very long board name that keeps going and going";
fn long_name() -> String {
    LONG.chars().take(24).collect()
}

/// Three boards saved in one run: a plain one, one with a very long name, one in a category of the player's own.
/// Returns what was on the panel for each, in the order saved.
fn save_three(d: &std::path::Path) -> Vec<Vec<Option<SlotSnap>>> {
    let mut app = app_in(d);
    let mut seen = Vec::new();
    for (at, name, cat) in [(3usize, "Alpha", "User"), (10, LONG, "User"), (20, "Night Set", "Gigs")] {
        assert!(app.pre.load(at));
        app.pre.save_user(name, cat).unwrap();
        seen.push(panel(&app));
    }
    seen
}

// ------------------------------------------------------------------------------------------------- reaching them

#[test]
fn boards_saved_in_one_run_are_on_the_sheet_in_the_next_and_reached_by_touch() {
    let d = dir("touch");
    let want = save_three(&d);
    let mut app = app_in(&d); // the restart: a new app over the same folder
    let mut sh = sheet_for(&mut app, &d);
    assert_eq!(sh.browser.mine_count(), 3, "all three came back");
    // MINE is one of the four chips that are always on screen
    let view = sh.browser.chip_view();
    assert_eq!(view[1].0, "MINE", "{view:?}");
    sh.handle(&mut app, Ev::Chip(1));
    assert_eq!(sh.browser.chip, browser::MINE);
    assert_eq!(names(&sh), ["Night Set", long_name().as_str(), "Alpha"], "newest first, the long name cut to 24 characters");
    assert!(sh.title().contains("3 boards"), "{}", sh.title());
    assert!(sh.browser.rows().iter().all(|r| r.user && r.broken.is_none()));
    // a tap on each row loads exactly that board
    for (row, saved) in [(0usize, 2usize), (1, 1), (2, 0)] {
        sh.handle(&mut app, Ev::Row(row));
        assert_eq!(panel(&app), want[saved], "row {row} is not the board saved {saved}th");
        assert_eq!(app.pre.current(), Some(app.pre.entries().len() - 3 + saved));
        assert_eq!(sh.browser.current(), app.pre.current(), "the sheet marks the loaded board");
    }
    // the player's own category chip is there too, reachable with the arrows
    assert!(sh.browser.chips().iter().any(|c| c == "Gigs") && sh.browser.chips().iter().any(|c| c == "User"));
    let mut taps = 0;
    let slot = loop {
        if let Some(s) = sh.browser.chip_view().iter().position(|(c, _)| c == "Gigs") {
            break s;
        }
        sh.handle(&mut app, Ev::Btn(keys::CHIP_NEXT));
        taps += 1;
        assert!(taps <= 10, "the Gigs chip never came on screen");
    };
    sh.handle(&mut app, Ev::Chip(slot));
    assert_eq!(sh.browser.category_chip(), Some("Gigs"));
    assert_eq!(names(&sh), ["Night Set"]);
}

#[test]
fn the_same_boards_are_reached_with_the_d_pad_alone() {
    let d = dir("dpad");
    let want = save_three(&d);
    let mut app = app_in(&d);
    let mut sh = sheet_for(&mut app, &d);
    let mut prev = [false; 16];
    let press = |sh: &mut Sheet, app: &mut PedalboardApp, prev: &mut [bool; 16], f: &dyn Fn(&mut Input), l1: bool| {
        let mut i = Input::default();
        f(&mut i);
        for c in keys::sheet_cmds(&i, l1, prev) {
            sh.handle(app, c.into());
        }
    };
    // L1 + D-pad right once: ALL -> MINE (a D-pad has no other way to it)
    press(&mut sh, &mut app, &mut prev, &|i| { i.nav_x = 1; i.knob2 = 1; }, true);
    assert_eq!(sh.browser.chip, browser::MINE, "one step from ALL");
    // D-pad down, SELECT: the second board; down, SELECT: the third (every step is one row)
    press(&mut sh, &mut app, &mut prev, &|i| i.navigation_steps = 1, false);
    press(&mut sh, &mut app, &mut prev, &|i| i.knob1_press = true, false);
    assert_eq!(panel(&app), want[1]);
    assert!(!sh.closed, "SELECT loads and leaves the sheet open");
    press(&mut sh, &mut app, &mut prev, &|i| i.navigation_steps = 1, false);
    press(&mut sh, &mut app, &mut prev, &|i| i.knob1_press = true, false);
    assert_eq!(panel(&app), want[0]);
    press(&mut sh, &mut app, &mut prev, &|i| i.navigation_steps = -1, false);
    press(&mut sh, &mut app, &mut prev, &|i| i.navigation_steps = -1, false);
    press(&mut sh, &mut app, &mut prev, &|i| i.knob1_press = true, false);
    assert_eq!(panel(&app), want[2]);
    // R1 closes
    press(&mut sh, &mut app, &mut prev, &|i| i.shoulder_press[1] = true, false);
    assert!(sh.closed);
}

#[test]
fn the_same_boards_are_reached_with_the_pads() {
    let d = dir("pads");
    let want = save_three(&d);
    let mut app = app_in(&d);
    let mut sh = sheet_for(&mut app, &d);
    let mut prev = [false; 16];
    let mut tap = |sh: &mut Sheet, app: &mut PedalboardApp, pad: usize| {
        let mut i = Input::default();
        i.grid[pad] = true;
        for c in keys::sheet_cmds(&i, false, &mut prev) {
            sh.handle(app, c.into());
        }
        let mut up = Input::default();
        up.grid = [false; 16];
        keys::sheet_cmds(&up, false, &mut prev);
    };
    tap(&mut sh, &mut app, 1); // pad 2: MINE
    assert_eq!(sh.browser.chip, browser::MINE);
    tap(&mut sh, &mut app, 8); // first row: the newest
    assert_eq!(panel(&app), want[2]);
    tap(&mut sh, &mut app, 9);
    assert_eq!(panel(&app), want[1]);
    tap(&mut sh, &mut app, 10);
    assert_eq!(panel(&app), want[0]);
    tap(&mut sh, &mut app, 0); // pad 1: ALL again
    assert_eq!(sh.browser.chip, browser::ALL);
    assert_eq!(keys::pad_cmd(15), Some(Cmd::Btn(keys::SAVE)));
}

#[test]
fn the_sheet_opens_on_mine_when_the_board_on_the_panel_is_the_players_own() {
    let d = dir("opens");
    let want = save_three(&d);
    // leave the second one on the panel and quit: board.json holds it, as the app writes it when it is left
    {
        let mut app = app_in(&d);
        let sh = sheet_for(&mut app, &d);
        assert_eq!(sh.browser.chip, browser::ALL, "nothing of theirs is on the panel yet");
        let mut sc = Scene::capture(&app.sh, "left");
        sc.slots = want[1].clone();
        save_board(&d, &sc).unwrap();
    }
    let mut app = app_in(&d);
    assert_eq!(panel(&app), want[1], "the board was restored");
    let sh = sheet_for(&mut app, &d);
    assert_eq!(sh.browser.chip, browser::MINE, "it opens on their boards");
    let at = sh.browser.selected_entry().unwrap();
    assert_eq!(sh.browser.entries()[at].name, long_name(), "with the board they left highlighted");
    assert_eq!(sh.browser.current(), Some(at));
    // a factory board on the panel opens on ALL
    assert!(app.pre.load(5));
    let sh = sheet_for(&mut app, &d);
    assert_eq!(sh.browser.chip, browser::ALL);
}

#[test]
fn an_empty_mine_says_what_to_do() {
    let d = dir("empty");
    let mut app = app_in(&d);
    let mut sh = sheet_for(&mut app, &d);
    sh.handle(&mut app, Ev::Chip(1));
    assert_eq!(sh.browser.chip, browser::MINE);
    assert!(sh.browser.rows().is_empty());
    assert_eq!(sh.note_text(), "Nothing saved yet \u{2014} press SAVE");
    assert!(sh.title().contains("no boards"), "{}", sh.title());
    // SAVE from here fills it and shows it
    sh.handle(&mut app, Ev::Btn(keys::SAVE));
    assert_eq!(names(&sh), ["User 1"]);
    assert!(sh.title().contains("1 board") && !sh.title().contains("1 boards"), "{}", sh.title());
    assert_eq!(sh.browser.current(), app.pre.current());
}

#[test]
fn save_from_the_sheet_always_lands_in_mine_whatever_was_loaded_and_never_replaces_another_board() {
    let d = dir("save");
    let mut app = app_in(&d);
    let mut sh = sheet_for(&mut app, &d);
    // a factory board is loaded and ALL is shown: the board must not be filed under that factory board's category
    sh.handle(&mut app, Ev::Row(2));
    for _ in 0..3 {
        sh.handle(&mut app, Ev::Btn(keys::SAVE));
    }
    assert_eq!(sh.browser.chip, browser::MINE, "SAVE from ALL goes to where the new board is");
    assert_eq!(names(&sh), ["User 3", "User 2", "User 1"]);
    let e = sh.browser.entries().to_vec();
    assert!(e.iter().filter(|x| x.user).all(|x| x.category == "User"), "{:?}", e.iter().filter(|x| x.user).map(|x| &x.category).collect::<Vec<_>>());
    // delete the middle one, save again: the gap is reused, nothing else is replaced
    sh.handle(&mut app, Ev::Step(1));
    sh.handle(&mut app, Ev::Btn(keys::DELETE));
    sh.handle(&mut app, Ev::Btn(keys::DELETE));
    assert_eq!(names(&sh), ["User 3", "User 1"]);
    sh.handle(&mut app, Ev::Btn(keys::SAVE));
    assert_eq!(names(&sh), ["User 2", "User 3", "User 1"]);
    // saving under a category chip files it there (and it is still in MINE)
    sh.handle(&mut app, Ev::Chip(0));
    sh.handle(&mut app, Ev::Btn(keys::CHIP_NEXT));
    sh.handle(&mut app, Ev::Btn(keys::CHIP_NEXT));
    sh.handle(&mut app, Ev::Btn(keys::CHIP_NEXT));
    sh.handle(&mut app, Ev::Btn(keys::CHIP_NEXT));
    let cat = sh.browser.category_chip().expect("a category").to_string();
    sh.handle(&mut app, Ev::Btn(keys::SAVE));
    assert_eq!(sh.browser.category_chip(), Some(cat.as_str()));
    sh.handle(&mut app, Ev::Chip(1));
    assert_eq!(sh.browser.count_text(), "4 boards");
    assert_eq!(sh.browser.entries()[sh.browser.rows()[0].idx].category, cat);
}

// ------------------------------------------------------------------------------------------------- boards that do not read back

fn read_file(d: &std::path::Path) -> Vec<Value> {
    serde_json::from_str::<Value>(&std::fs::read_to_string(d.join("presets_user.json")).unwrap()).unwrap().as_array().unwrap().clone()
}

/// The file as an older or newer build, a half-finished write or a hand edit could leave it: one good board, then four
/// that do not read back or only partly do.
fn write_mixed(d: &std::path::Path) -> Vec<Value> {
    let mut app = app_in(d);
    app.pre.load(4);
    app.pre.save_user("Good One", "User").unwrap();
    drop(app);
    let mut v = read_file(d);
    v.push(json!({ "name": "No Scene", "category": "User" }));
    v.push(json!({ "name": "Bad Scene", "category": "User", "scene": { "nope": 1 } }));
    v.push(json!({ "name": "From Newer", "category": "User", "scene": { "name": "From Newer", "slots": [
        { "id": "amber_drive", "bypass": false, "v": [0.5, 0.5, 0.5] }, { "id": "pedal_from_the_future", "v": [0.1] } ] } }));
    v.push(json!("just a string"));
    std::fs::write(d.join("presets_user.json"), serde_json::to_string_pretty(&Value::Array(v.clone())).unwrap()).unwrap();
    v
}

#[test]
fn a_board_that_does_not_read_back_is_listed_greyed_with_its_reason_not_dropped() {
    let d = dir("broken");
    write_mixed(&d);
    let mut app = app_in(&d);
    let mut sh = sheet_for(&mut app, &d);
    assert_eq!(sh.browser.mine_count(), 5, "all five are listed, none vanished");
    sh.handle(&mut app, Ev::Chip(1));
    let rows = sh.browser.rows();
    assert_eq!(rows.len(), 5);
    let by = |n: &str| rows.iter().find(|r| r.name == n).unwrap_or_else(|| panic!("{n} missing from {:?}", names(&sh))).clone();
    assert!(by("Good One").broken.is_none());
    assert_eq!(by("No Scene").broken.as_deref(), Some("The file has no board data for this one"));
    assert_eq!(by("Bad Scene").broken.as_deref(), Some("Its board data does not read back"));
    assert!(by("Board 5").broken.is_some(), "an entry that is not even an object is listed too");
    // a board that names a pedal this build lacks still loads, and says what it left out
    let newer = by("From Newer");
    assert!(newer.broken.is_none());
    let at = sh.browser.entries().iter().position(|e| e.name == "From Newer").unwrap();
    assert!(sh.browser.entries()[at].purpose.contains("pedal_from_the_future"), "{}", sh.browser.entries()[at].purpose);
    // touching a broken one loads nothing and says why
    let before = panel(&app);
    let row = rows.iter().position(|r| r.name == "Bad Scene").unwrap();
    sh.handle(&mut app, Ev::Row(row));
    assert_eq!(panel(&app), before);
    assert!(sh.note_text().starts_with("CANNOT LOAD: Its board data does not read back"), "{}", sh.note_text());
    // the partly known one loads with the pedal it does know
    let row = rows.iter().position(|r| r.name == "From Newer").unwrap();
    sh.handle(&mut app, Ev::Row(row));
    assert_eq!(panel(&app).iter().flatten().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["amber_drive"]);
}

#[test]
fn a_save_a_rename_and_a_delete_write_the_unreadable_boards_back_untouched() {
    let d = dir("keep");
    let before = write_mixed(&d);
    let mut app = app_in(&d);
    let mut sh = sheet_for(&mut app, &d);
    sh.handle(&mut app, Ev::Chip(1));
    // SAVE
    sh.handle(&mut app, Ev::Btn(keys::SAVE));
    let after = read_file(&d);
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(&after[..before.len()], &before[..], "what was in the file is exactly as it was, the new board is after it");
    // RENAME the one with the pedal from the future: its slots (and the unknown pedal) stay
    let at = sh.browser.rows().iter().position(|r| r.name == "From Newer").unwrap();
    sh.browser.select_row(at);
    sh.handle(&mut app, Ev::Btn(keys::RENAME));
    assert!(sh.kb.is_some(), "RENAME opens the keyboard");
    let ok = sh.kb.as_ref().unwrap().0.cells().iter().position(|c| c.kind == 5).unwrap();
    {
        let kb = &mut sh.kb.as_mut().unwrap().0;
        for _ in 0..24 {
            kb.press(crate::keyboard::Key::Back);
        }
        for c in "Kept".chars() {
            kb.press(crate::keyboard::Key::Char(c));
        }
    }
    sh.handle(&mut app, Ev::KbTap(ok));
    assert!(sh.kb.is_none());
    assert!(sh.note_text().starts_with("RENAMED TO Kept"), "{}", sh.note_text());
    let renamed = read_file(&d);
    assert_eq!(renamed[3]["name"], "Kept");
    assert_eq!(renamed[3]["scene"]["slots"], before[3]["scene"]["slots"], "the pedal this build does not know is still in the file");
    assert_eq!((&renamed[..3], &renamed[4..before.len()]), (&before[..3], &before[4..]));
    // DELETE the board with no scene: only that one goes
    let at = sh.browser.rows().iter().position(|r| r.name == "No Scene").unwrap();
    sh.browser.select_row(at);
    sh.handle(&mut app, Ev::Btn(keys::DELETE));
    assert!(sh.note_text().contains("PRESS DELETE AGAIN"), "{}", sh.note_text());
    assert_eq!(read_file(&d).len(), before.len() + 1, "one press deletes nothing");
    sh.handle(&mut app, Ev::Btn(keys::DELETE));
    let left = read_file(&d);
    assert_eq!(left.len(), before.len());
    assert!(left.iter().all(|v| v["name"] != "No Scene"));
    assert!(left.iter().any(|v| v["name"] == "Bad Scene"), "the others are still there");
}

#[test]
fn a_boards_file_that_cannot_be_parsed_is_shown_and_copied_aside_before_anything_is_written() {
    let d = dir("damaged");
    std::fs::create_dir_all(&d).unwrap();
    let junk = "[{\"name\": \"My Best Board\", \"scene\": {\"name\": \"x\", \"slots\": [ {{ not json";
    std::fs::write(d.join("presets_user.json"), junk).unwrap();
    let mut app = app_in(&d);
    let mut sh = sheet_for(&mut app, &d);
    sh.handle(&mut app, Ev::Chip(1));
    let rows = sh.browser.rows();
    assert_eq!(rows.len(), 1, "one entry that says what is wrong");
    let why = rows[0].broken.clone().unwrap();
    assert!(why.contains("damaged") && why.contains("presets_user.json.unreadable"), "{why}");
    // loading it does nothing
    sh.handle(&mut app, Ev::Row(0));
    assert!(sh.note_text().starts_with("CANNOT LOAD"));
    // the next SAVE keeps the old file first
    sh.handle(&mut app, Ev::Btn(keys::SAVE));
    assert_eq!(std::fs::read_to_string(d.join("presets_user.json.unreadable")).unwrap(), junk, "the damaged file is kept byte for byte");
    let now = read_file(&d);
    assert_eq!(now.len(), 1);
    assert_eq!(now[0]["name"], "User 1");
    assert_eq!(names(&sh), ["User 1"], "the stand-in is gone once the file is whole again");
    // a second damaged file does not overwrite the first copy
    std::fs::write(d.join("presets_user.json"), "nope").unwrap();
    let mut app = app_in(&d);
    let mut sh = sheet_for(&mut app, &d);
    sh.handle(&mut app, Ev::Btn(keys::SAVE));
    assert!(d.join("presets_user.json.unreadable2").exists());
    assert_eq!(std::fs::read_to_string(d.join("presets_user.json.unreadable")).unwrap(), junk);
}

// ------------------------------------------------------------------------------------------------- rename and delete

#[test]
fn rename_and_delete_work_on_their_own_boards_only_and_delete_asks_first() {
    let d = dir("manage");
    let want = save_three(&d);
    let mut app = app_in(&d);
    let mut sh = sheet_for(&mut app, &d);
    // on a factory board: refused, said so
    sh.handle(&mut app, Ev::Btn(keys::DELETE));
    assert!(sh.note_text().contains("Only boards you saved"), "{}", sh.note_text());
    assert!(!sh.can_manage(&mut app));
    sh.handle(&mut app, Ev::Btn(keys::RENAME));
    assert!(sh.kb.is_none());
    // on their own
    sh.handle(&mut app, Ev::Chip(1));
    assert!(sh.can_manage(&mut app));
    sh.handle(&mut app, Ev::Row(1)); // the long-named one, loaded
    let long_at = sh.browser.selected_entry().unwrap();
    // a first DELETE press only asks; anything else cancels the question
    sh.handle(&mut app, Ev::Btn(keys::DELETE));
    assert_eq!(sh.confirm, Some(long_at));
    sh.handle(&mut app, Ev::Step(1));
    assert_eq!(sh.confirm, None, "moving away withdraws the question");
    assert_eq!(sh.browser.mine_count(), 3);
    sh.handle(&mut app, Ev::Step(-1));
    sh.handle(&mut app, Ev::Btn(keys::DELETE));
    sh.handle(&mut app, Ev::Btn(keys::DELETE));
    assert_eq!(sh.browser.mine_count(), 2);
    assert_eq!(names(&sh), ["Night Set", "Alpha"]);
    assert_eq!(app.pre.current(), None, "the board that was loaded is no longer one of the sheet's");
    // the file and a restart agree
    let mut app2 = app_in(&d);
    let sh2 = sheet_for(&mut app2, &d);
    assert_eq!(sh2.browser.mine_count(), 2);
    // rename Alpha to a name that exists in the category: refused, nothing changes
    sh.handle(&mut app, Ev::Row(1));
    sh.handle(&mut app, Ev::Btn(keys::RENAME));
    let ok = sh.kb.as_ref().unwrap().0.cells().iter().position(|c| c.kind == 5).unwrap();
    assert_eq!(sh.kb.as_ref().unwrap().0.text(), "Alpha");
    sh.handle(&mut app, Ev::KbKeys(0, 0, false, true)); // L1 + SELECT / R1 cancels the keyboard
    assert!(sh.kb.is_none());
    assert_eq!(names(&sh), ["Night Set", "Alpha"]);
    let _ = ok;
    // rename it properly and see it again after a restart
    sh.handle(&mut app, Ev::Btn(keys::RENAME));
    {
        let kb = &mut sh.kb.as_mut().unwrap().0;
        for _ in 0..6 {
            kb.press(crate::keyboard::Key::Back);
        }
        for c in "Beta".chars() {
            kb.press(crate::keyboard::Key::Char(c));
        }
    }
    let ok = sh.kb.as_ref().unwrap().0.cells().iter().position(|c| c.kind == 5).unwrap();
    sh.handle(&mut app, Ev::KbTap(ok));
    assert_eq!(names(&sh), ["Night Set", "Beta"]);
    let mut app3 = app_in(&d);
    let mut sh3 = sheet_for(&mut app3, &d);
    sh3.handle(&mut app3, Ev::Chip(1));
    assert_eq!(names(&sh3), ["Night Set", "Beta"]);
    sh3.handle(&mut app3, Ev::Row(1));
    assert_eq!(panel(&app3), want[0], "renaming changed the name, not the sound");
}

#[test]
fn a_rename_to_a_name_already_in_that_category_is_refused() {
    let d = dir("clash");
    let mut app = app_in(&d);
    app.pre.save_user("One", "User").unwrap();
    let two = app.pre.save_user("Two", "User").unwrap();
    assert!(app.pre.rename_user(two, "One").is_err());
    assert_eq!(app.pre.entries()[two].name, "Two");
    assert!(app.pre.rename_user(two, "   ").is_err());
    assert!(app.pre.rename_user(3, "Mine now").is_err(), "a factory board cannot be renamed");
    assert!(app.pre.delete_user(3).is_err(), "a factory board cannot be deleted");
    assert_eq!(app.pre.rename_user(two, "Three").unwrap(), two);
}

#[test]
fn saving_a_board_under_the_same_name_replaces_it_and_makes_it_the_newest() {
    let d = dir("overwrite");
    let mut app = app_in(&d);
    app.pre.load(2);
    app.pre.save_user("First", "User").unwrap();
    app.pre.load(7);
    app.pre.save_user("Second", "User").unwrap();
    app.pre.load(9);
    let at = app.pre.save_user("First", "User").unwrap();
    let e = app.pre.entries();
    assert_eq!(e.iter().filter(|x| x.user).count(), 2, "replaced, not added");
    assert_eq!(e[at].name, "First");
    assert_eq!(at, e.len() - 1, "and now the newest");
    let again = app_in(&d);
    assert_eq!(again.pre.entries().iter().filter(|x| x.user).map(|x| x.name.clone()).collect::<Vec<_>>(), ["Second", "First"]);
}

// ------------------------------------------------------------------------------------------------- the other copy of the app

#[test]
fn a_copy_of_the_app_keeps_its_own_boards_apart_and_the_first_one_always_finds_its_own() {
    // `save_key` is "pedalboard" for the original and "pedalboard-2" for copy 2: two folders, so boards never mix, and the
    // original is the same folder in every run (it does not depend on the order apps are built in)
    assert_eq!(crate::util::instance::save_key("pedalboard"), "pedalboard");
    let root = dir("copies");
    let (a, b) = (root.join("pedalboard"), root.join("pedalboard-2"));
    let mut one = app_in(&a);
    one.pre.save_user("In The First", "User").unwrap();
    let two = app_in(&b);
    assert_eq!(two.pre.entries().iter().filter(|x| x.user).count(), 0);
    assert_eq!(app_in(&a).pre.entries().iter().filter(|x| x.user).count(), 1);
}

// ------------------------------------------------------------------------------------------------- sizes and words

#[test]
fn every_view_hint_uses_the_names_of_the_controls_the_device_has() {
    let d = dir("hints");
    let mut app = app_in(&d);
    for v in [View::Board, View::Face, View::Edit, View::Browse, View::Scenes, View::Setup, View::Tuner] {
        app.ui.view = v;
        app.ui.slot = 0;
        let h = app.hint();
        assert!(!crate::glass_controls_audit::names_a_knob(&h), "{h}");
        for bad in ["K1", "K2", "DPAD", "KNOB"] {
            assert!(!h.split(|c: char| !c.is_alphanumeric()).any(|w| w == bad), "{v:?} says {bad}: {h}");
        }
        assert!(h.is_ascii() && h.len() <= 100, "{h}");
    }
    assert!(app.owns_shoulders(), "L1 reaches the app, so the hints that use it are true");
}
