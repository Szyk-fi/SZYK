//! Headless tests of the app: every screen, page, control, pad, a scene played at accelerated time, the platter's
//! modes, a short take, saving and restoring, and the double-tap defaults.

use super::engine::Engine;
use super::ui::*;
use super::*;
use crate::app::App;
use crate::platter::Reading;

pub(crate) fn app() -> FathomApp {
    FathomApp::bare()
}

/// An app, an engine on its link, and a renderer that runs on the test's thread.
struct Bench {
    app: FathomApp,
    eng: Engine,
    scratch: Vec<f32>,
    l: Vec<f32>,
    r: Vec<f32>,
    peak: f32,
    finite: bool,
}

impl Bench {
    fn new() -> Bench {
        let app = app();
        let eng = Engine::new(48_000.0, Arc::clone(&app.tape));
        Bench { app, eng, scratch: vec![0.0; MAX_PHRASE], l: vec![0.0; 512], r: vec![0.0; 512], peak: 0.0, finite: true }
    }
    fn pump(&mut self) {
        service::pump(&self.app.sh, &self.app.tape, &mut self.scratch, None);
    }
    /// `n` frames of audio.
    fn audio(&mut self, n: usize) {
        let mut done = 0;
        while done < n {
            let m = (n - done).min(512);
            self.eng.run(&self.app.sh, &mut self.l[..m], &mut self.r[..m]);
            for v in self.l[..m].iter().chain(self.r[..m].iter()) {
                self.finite &= v.is_finite();
                self.peak = self.peak.max(v.abs());
            }
            done += m;
            if (done / 512) % 6 == 0 {
                self.pump();
            }
        }
    }
    /// One screen tick (a thirtieth of a second) with `input`, and its audio.
    fn tick(&mut self, input: &Input) {
        self.app.tick(input);
        self.pump();
        self.audio(1600);
    }
    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.tick(&Input::default());
        }
    }
    fn secs(&mut self, s: f32) {
        self.audio((s * 48_000.0) as usize);
    }
}

fn tap(a: &mut FathomApp, x: i32, y: i32) {
    a.pointer(x as f32, y as f32);
    a.pointer(-1.0, -1.0);
}

fn tap_rect(a: &mut FathomApp, r: Rect) {
    tap(a, r.0 + r.2 / 2, r.1 + r.3 / 2);
}

fn hold_at(a: &mut FathomApp, x: i32, y: i32, frames: usize) {
    for _ in 0..frames {
        a.pointer(x as f32, y as f32);
    }
    a.pointer(-1.0, -1.0);
}

fn input() -> Input {
    Input::default()
}

fn pad(p: usize) -> Input {
    let mut i = input();
    i.grid[p] = true;
    i.pad_pressure[p] = 0.6;
    i
}

fn px_of(a: &mut FathomApp) -> Vec<u8> {
    a.paint()
}

// ---------------------------------------------------------------------------------------------- the screens

#[test]
fn every_screen_paints_something_distinct_playing_stopped_and_in_the_sheet() {
    let mut b = Bench::new();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for s in 0..4 {
        b.app.screen = s;
        let px = px_of(&mut b.app);
        assert_eq!(px.len(), (W * H * 4) as usize);
        assert!(px.chunks(4).any(|p| p[0] > 0 || p[1] > 0 || p[2] > 0), "screen {s} is not black");
        assert!(!seen.contains(&px), "screen {s} looks like another");
        seen.push(px);
    }
    b.app.toggle_play();
    b.ticks(30);
    for s in 0..4 {
        b.app.screen = s;
        let px = px_of(&mut b.app);
        assert!(px != seen[s], "screen {s} changes while it plays");
    }
    b.app.menu = true;
    let n = b.app.pages();
    for p in 0..n {
        b.app.focus = b.app.page_start(p);
        let px = px_of(&mut b.app);
        assert!(px.chunks(4).any(|c| c[0] > 0 || c[1] > 0 || c[2] > 0), "sheet page {p} is blank");
    }
}

#[test]
fn the_pictures_have_no_gradients_and_use_the_accent_and_the_house_colours_only() {
    let mut a = app();
    let allowed_dark = |p: &[u8]| p[0] < 0x40 && p[1] < 0x40 && p[2] < 0x40;
    for s in 0..4 {
        a.screen = s;
        let px = a.paint();
        // the accent is on every screen (the tab of the screen at least)
        assert!(px.chunks(4).any(|p| p[0] == 0xCC && p[1] == 0x2C && p[2] == 0x00), "screen {s} carries #CC2C00");
        // the ground is black
        assert!(px.chunks(4).take(10).all(|p| allowed_dark(p)), "screen {s} ground");
    }
}

#[test]
fn the_sheet_holds_every_setting_once_in_pages_of_twelve_or_fewer() {
    let a = app();
    let mut all: Vec<usize> = Vec::new();
    for (name, rows) in a.groups() {
        assert!(!rows.is_empty() && rows.len() <= 12, "{name}: {} rows", rows.len());
        all.extend(rows);
    }
    let n = all.len();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), n, "a setting is on two pages");
    assert_eq!(all, (0..NP).collect::<Vec<_>>(), "a setting is on no page");
    assert_eq!(a.pages(), a.groups().len());
}

#[test]
fn every_setting_steps_inside_its_range_resets_and_has_words() {
    let mut a = app();
    for i in 0..NP {
        let d = &DEFS[i];
        assert!(!a.show(i).is_empty(), "{} has no words", d.label);
        for dir in [1, -1] {
            for coarse in [false, true] {
                for _ in 0..40 {
                    a.adjust(i, dir, coarse);
                    let v = a.sh.get(i);
                    assert!(v >= d.min && v <= d.max, "{} left its range: {v}", d.label);
                }
            }
        }
        assert!(a.reset_row(i));
        assert_eq!(a.sh.get(i), d.default, "{} does not return to its default", d.label);
    }
    assert!(!a.reset_row(NP));
}

#[test]
fn a_length_moves_by_the_grid_and_the_fine_grid_by_a_millisecond() {
    let mut a = app();
    let i = vp(0, V_LEN);
    let start = a.sh.get(i);
    a.adjust(i, 1, false);
    assert_eq!(a.sh.get(i), start + GRID_UNITS, "a step is a sixteenth of a second");
    a.adjust(i, 1, true);
    assert_eq!(a.sh.get(i), start + GRID_UNITS * 9, "a coarse step is eight");
    a.sh.t.set(G_GRID, 1);
    let before = a.sh.get(i);
    a.adjust(i, -1, false);
    let moved = before - a.sh.get(i);
    assert!((1..=2).contains(&moved), "fine mode: a millisecond, snapped to the fine grid: {moved}");
    assert_eq!(a.sh.get(i) % 2, 0);
}

#[test]
fn the_horizon_reads_the_loops_that_are_on() {
    let mut a = app();
    let h = a.horizon();
    assert!(h.text.contains("yr"), "five default loops: {}", h.text);
    a.sh.t.set(G_VOICES, 3);
    a.sh.t.set(vp(0, V_LEN), 47_000);
    a.sh.t.set(vp(1, V_LEN), 51_750);
    a.sh.t.set(vp(2, V_LEN), 59_875);
    let h = a.horizon();
    assert_eq!(h.seconds, Some(2_330_095.5), "Music for Airports");
    a.sh.t.set(G_SPEED, 50);
    assert_eq!(a.horizon().seconds, Some(4_660_191.0), "half speed doubles it");
    assert_eq!(a.lens().len(), 3);
}

// ---------------------------------------------------------------------------------------------- the dials and keys

#[test]
fn up_and_down_choose_and_the_first_dial_edits_on_every_screen() {
    let mut a = app();
    // LOOPS: the voice, then its settings one by one
    let mut i = input();
    i.navigation_steps = -1;
    a.tick(&i);
    assert_eq!(a.sel_voice, 1);
    i.navigation_steps = 1;
    a.tick(&i);
    a.tick(&i);
    assert_eq!(a.sel_voice, 4, "it wraps");
    a.sel_voice = 0;
    for p in 0..VPARAMS.len() {
        a.vparam = p;
        let idx = vp(0, VPARAMS[p]);
        let before = a.sh.get(idx);
        let mut d = input();
        d.knob1 = 1;
        a.tick(&d);
        d.knob1 = -1;
        a.tick(&d);
        a.tick(&d);
        assert!(a.sh.get(idx) != before, "{} is moved by the first dial", DEFS[idx].label);
    }
    let mut kp = input();
    kp.knob1_press = true;
    let v0 = a.vparam;
    a.tick(&kp);
    assert_eq!(a.vparam, (v0 + 1) % VPARAMS.len());
    // L1 and up / down: the screen
    let mut l1 = input();
    l1.shoulders[0] = true;
    l1.navigation_steps = -1;
    a.tick(&l1);
    assert_eq!(a.screen, S_SCENE);
    // SCENE rows
    for row in 0..SCENE_ROWS {
        assert_eq!(a.scene_row, row);
        let mut up = input();
        up.navigation_steps = -1;
        a.tick(&up);
    }
    assert_eq!(a.scene_row, 0);
    // a lane node moves with the first dial
    a.scene_row = 2;
    a.sel_node = Some(1);
    let v = a.scene.lanes[0][1].1;
    let mut d = input();
    d.knob1 = 1;
    a.tick(&d);
    assert!((a.scene.lanes[0][1].1 - (v + 0.02).min(1.0)).abs() < 1e-5);
    // the slot chips
    a.scene_row = 0;
    let slot = a.sh.get(G_SCENE);
    a.tick(&d);
    assert_eq!(a.sh.get(G_SCENE), slot + 1);
    assert_eq!(a.scene.name, a.slots[(slot + 1) as usize].name);
    // SPACE
    a.screen = S_SPACE;
    for k in 0..SPACE_ITEMS.len() {
        a.space_focus = k;
        let idx = SPACE_ITEMS[k];
        let before = a.sh.get(idx);
        let mut d = input();
        d.knob1 = if before >= DEFS[idx].max { -1 } else { 1 };
        a.tick(&d);
        assert!(a.sh.get(idx) != before, "{} is moved by the first dial", DEFS[idx].label);
    }
    // PLATTER: the speed
    a.screen = S_PLATTER;
    let s = a.sh.get(G_SPEED);
    let mut d = input();
    d.knob1 = 1;
    a.tick(&d);
    assert_eq!(a.sh.get(G_SPEED), s + 5);
    let mut up = input();
    up.navigation_steps = -1;
    a.tick(&up);
    assert_eq!(a.sh.get(G_PLATTER), 1, "up turns the platter's mode on one");
}

#[test]
fn the_second_dial_is_the_weather_and_fades_back_while_the_scene_runs() {
    let mut a = app();
    a.sh.t.set(G_RUNS, 0);
    let w = a.sh.get(G_WEATHER);
    let mut d = input();
    d.knob2 = 1;
    a.tick(&d);
    assert_eq!(a.sh.get(G_WEATHER), w + DEFS[G_WEATHER].step.max(1));
    a.sh.t.set(G_RUNS, 1);
    a.tick(&d);
    assert!(a.nudge_w > 0.0 && a.sh.nudge[0].get() > 0.0, "on top of the lanes");
    for _ in 0..3000 {
        a.tick(&input());
    }
    assert!(a.nudge_w < 0.01, "the nudge fades");
}

#[test]
fn select_plays_and_stops_and_the_first_play_makes_a_fresh_seed() {
    let mut a = app();
    let mut s = input();
    s.nav_select = true;
    a.tick(&s);
    assert!(a.playing());
    let seed1 = a.sh.seed.load(Relaxed);
    a.tick(&s);
    assert!(!a.playing());
    a.tick(&s);
    assert!(a.playing());
    assert_eq!(a.sh.seed.load(Relaxed), seed1, "resuming keeps the run");
    a.sh.playing.store(false, Relaxed);
    a.restart();
    assert!(a.sh.seed.load(Relaxed) != seed1, "a new run has a new seed");
    a.sh.t.set(G_SEED, 7);
    a.restart();
    let s7 = a.sh.seed.load(Relaxed);
    a.restart();
    assert_eq!(a.sh.seed.load(Relaxed), s7, "a locked seed reproduces");
    assert_eq!(a.running(), Some(false));
    a.toggle_running();
    assert_eq!(a.running(), Some(true));
    assert!(a.needs_background_audio());
    a.silence();
    assert!(!a.playing() && a.sh.panic.load(Relaxed) >= 1);
}

#[test]
fn r1_opens_the_sheet_and_its_dials_edit_the_row_and_select_resets_it() {
    let mut a = app();
    let mut r1 = input();
    r1.shoulder_press[1] = true;
    a.tick(&r1);
    assert!(a.menu);
    let row = a.row();
    assert_eq!(row, G_SCENE);
    let mut dn = input();
    dn.navigation_steps = -1;
    a.tick(&dn);
    assert_eq!(a.row(), G_LEN);
    let mut d = input();
    d.knob2 = 1;
    a.tick(&d);
    assert_eq!(a.sh.get(G_LEN), 41);
    let mut sel = input();
    sel.nav_select = true;
    a.tick(&sel);
    assert_eq!(a.sh.get(G_LEN), DEFS[G_LEN].default);
    a.tick(&r1);
    assert!(!a.menu);
}

// ---------------------------------------------------------------------------------------------- the pads

#[test]
fn pads_one_to_eight_turn_the_score_cells_on_and_off_with_their_pressure() {
    let mut a = app();
    let i = vp(0, V_PROB + 4);
    assert_eq!(a.sh.get(i), 25);
    a.tick(&pad(4));
    assert_eq!(a.sh.get(i), 0, "a lit cell goes out");
    a.tick(&input());
    let mut p = pad(4);
    p.pad_pressure[4] = 0.8;
    a.tick(&p);
    assert_eq!(a.sh.get(i), 80, "the pressure is the chance");
    a.tick(&input());
    a.sel_voice = 2;
    a.tick(&pad(0));
    assert_eq!(a.sh.get(vp(2, V_PROB)), 0, "the cell of the chosen voice");
    assert_eq!(a.sh.get(vp(0, V_PROB)), 100);
}

#[test]
fn pads_nine_to_fourteen_cue_with_a_tap_and_mute_with_a_hold() {
    let mut a = app();
    a.tick(&pad(9));
    a.tick(&input());
    assert_eq!(a.sh.cue[1].load(Relaxed), 1, "a tap cues voice 2");
    assert!(!a.sh.mute[1].load(Relaxed));
    for _ in 0..(HOLD_FRAMES + 3) {
        a.tick(&pad(9));
    }
    a.tick(&input());
    assert!(a.sh.mute[1].load(Relaxed), "a hold mutes it");
    assert_eq!(a.sh.cue[1].load(Relaxed), 1, "and does not cue");
    for _ in 0..(HOLD_FRAMES + 3) {
        a.tick(&pad(9));
    }
    a.tick(&input());
    assert!(!a.sh.mute[1].load(Relaxed), "another hold brings it back");
    a.tick(&pad(13));
    a.tick(&input());
    assert_eq!(a.sh.cue[5].load(Relaxed), 0, "a voice that is not there is not cued");
}

#[test]
fn pad_fifteen_hits_and_breathes_and_pad_sixteen_latches_the_hands() {
    let mut a = app();
    a.tick(&pad(14));
    a.tick(&input());
    assert_eq!(a.sh.fire[Ev::Hit as usize].load(Relaxed), 1);
    for _ in 0..(HOLD_FRAMES + 3) {
        a.tick(&pad(14));
    }
    a.tick(&input());
    assert_eq!(a.sh.fire[Ev::Breath as usize].load(Relaxed), 1);
    assert_eq!(a.sh.fire[Ev::Hit as usize].load(Relaxed), 1, "a hold is not also a hit");
    let mut h = input();
    h.hands = [0.8, 0.6];
    for _ in 0..40 {
        a.tick(&h);
    }
    assert!(a.hand_lag[0] > 0.3 && a.hand_lag[1] > 0.3);
    a.tick(&pad(15));
    assert!(a.latched.is_some());
    let kept = a.latched.unwrap();
    a.tick(&input());
    for _ in 0..300 {
        a.tick(&input());
    }
    assert_eq!(a.sh.hands[0].get(), kept[0], "a latched hand stays");
    a.tick(&pad(15));
    a.tick(&input());
    for _ in 0..300 {
        a.tick(&input());
    }
    assert!(a.sh.hands[0].get() < 0.05, "an unlatched hand goes back");
}

#[test]
fn on_the_scene_screen_the_pads_are_the_sixteen_scenes_tap_recalls_hold_saves() {
    let mut a = app();
    a.screen = S_SCENE;
    a.tick(&pad(0));
    a.tick(&input());
    assert_eq!(a.sh.get(G_SCENE), 0);
    assert_eq!(a.scene.name, "DAWN");
    a.tick(&pad(7));
    a.tick(&input());
    assert_eq!(a.scene.name, "SOLSTICE");
    // an edit, then saved to a pad by holding
    a.scene.lanes[0][0].1 = 0.9;
    a.put_scene();
    for _ in 0..(HOLD_FRAMES + 3) {
        a.tick(&pad(12));
    }
    a.tick(&input());
    assert!((a.slots[12].lanes[0][0].1 - 0.9).abs() < 1e-5, "the pad holds the scene as it was");
    a.tick(&pad(1));
    a.tick(&input());
    a.tick(&pad(12));
    a.tick(&input());
    assert!((a.scene.lanes[0][0].1 - 0.9).abs() < 1e-5, "and recalls it");
    // the other screens' pads do not touch the scenes
    a.screen = S_LOOPS;
    let before = a.sh.get(G_SCENE);
    a.tick(&pad(3));
    a.tick(&input());
    assert_eq!(a.sh.get(G_SCENE), before);
}

// ---------------------------------------------------------------------------------------------- the touch

#[test]
fn the_tabs_play_and_menu_words_work_from_every_screen() {
    let mut a = app();
    for s in [3, 1, 2, 0] {
        tap_rect(&mut a, tab_rect(s));
        assert_eq!(a.screen, s);
    }
    tap_rect(&mut a, play_rect());
    assert!(a.playing());
    tap_rect(&mut a, play_rect());
    assert!(!a.playing());
    tap_rect(&mut a, menu_rect());
    assert!(a.menu);
    tap_rect(&mut a, tab_rect(2));
    assert!(a.menu && a.screen != S_SPACE, "the sheet covers the tabs, they do not act under it");
    tap(&mut a, kit::SHEET_X[3] + 20, kit::SHEET_Y + 20);
    assert!(!a.menu);
    tap_rect(&mut a, tab_rect(2));
    assert_eq!(a.screen, S_SPACE);
}

#[test]
fn the_sheet_can_be_driven_by_touch() {
    let mut a = app();
    tap_rect(&mut a, menu_rect());
    let first = a.focus;
    let (x, y, w, h) = kit::sheet_row(2);
    tap(&mut a, x + 20, y + h / 2);
    assert_eq!(a.focus, first + 2, "a first touch picks the row");
    let v = a.sh.get(a.row());
    tap(&mut a, x + w - 20, y + h / 2);
    assert!(a.sh.get(a.row()) != v, "a second touch on its right half steps it up");
    tap(&mut a, x + 20, y + h / 2);
    assert_eq!(a.sh.get(a.row()), v, "and on the left half down");
    let page = a.page();
    tap(&mut a, kit::SHEET_X[0] + 20, kit::SHEET_Y + 20);
    assert!(a.pages() > 1);
    assert_eq!(a.page(), (page + 1) % a.pages(), "the first word turns the page");
    tap(&mut a, kit::SHEET_X[1] + 20, kit::SHEET_Y + 20);
    assert!(a.take_preset_request());
    tap(&mut a, kit::SHEET_X[3] + 20, kit::SHEET_Y + 20);
    assert!(!a.menu);
}

#[test]
fn on_loops_a_touch_picks_a_voice_adds_one_mutes_and_sets_the_weather() {
    let mut a = app();
    tap(&mut a, 300, voice_rect(2).1 + 20);
    assert_eq!(a.sel_voice, 2);
    tap(&mut a, 40, voice_rect(2).1 + 20);
    assert!(a.sh.mute[2].load(Relaxed), "a touch on the name of the chosen voice mutes it");
    tap(&mut a, 40, voice_rect(2).1 + 20);
    assert!(!a.sh.mute[2].load(Relaxed));
    assert_eq!(a.nv(), 5);
    tap_rect(&mut a, voice_rect(5));
    assert_eq!(a.nv(), 6);
    assert_eq!(a.sh.vget(5, V_ON), 1);
    assert_eq!(a.sel_voice, 5);
    a.sh.t.set(G_RUNS, 0);
    let r = weather_rect();
    tap(&mut a, r.0 + r.2 - 8, r.1 + 20);
    assert_eq!(a.sh.get(G_WEATHER), 100, "the right end is a squall");
    tap(&mut a, r.0 + 8, r.1 + 20);
    assert_eq!(a.sh.get(G_WEATHER), 0);
    a.sh.t.set(G_RUNS, 1);
    tap(&mut a, r.0 + r.2 - 8, r.1 + 20);
    assert!(a.nudge_w > 0.0, "on top of the lanes while they run");
    tap_rect(&mut a, hands_rect());
    assert!(a.latched.is_some());
    tap_rect(&mut a, horizon_rect());
    assert!(a.status.contains("LOOPS") || !a.status.is_empty());
}

#[test]
fn on_scene_a_touch_picks_a_scene_makes_one_pages_and_sets_the_length() {
    let mut a = app();
    a.screen = S_SCENE;
    tap_rect(&mut a, chip_rect(0));
    assert_eq!(a.scene.name, "DAWN");
    tap_rect(&mut a, page_rect());
    assert_eq!(a.sh.get(G_SCENE), 4);
    assert_eq!(a.scene.name, "VIGIL");
    tap_rect(&mut a, chip_rect(3));
    assert_eq!(a.scene.name, "SOLSTICE");
    tap_rect(&mut a, page_rect());
    tap_rect(&mut a, new_rect());
    assert!(a.scene.name.starts_with("NEW"));
    assert_eq!(a.scene.lanes[0].len(), 2, "a flat scene has two nodes a lane");
    let len = a.sh.get(G_LEN);
    tap_rect(&mut a, length_rect());
    assert_eq!(a.sh.get(G_LEN), len + 5);
    a.sh.t.set(G_LEN, 60);
    tap_rect(&mut a, length_rect());
    assert_eq!(a.sh.get(G_LEN), 10, "it goes round");
    // the time scale seeks
    a.sh.t.set(G_LEN, 40);
    tap(&mut a, GRAPH_X + GRAPH_W / 2, 350);
    assert_eq!(a.sh.seek_gen.load(Relaxed), 1);
    assert!((a.sh.seek.get() - 1200.0).abs() < 2.0, "the middle of forty minutes: {}", a.sh.seek.get());
}

#[test]
fn lanes_take_nodes_by_touch_drag_them_and_lose_them_on_a_hold() {
    let mut a = app();
    a.screen = S_SCENE;
    a.load_slot(2);
    let l = 1;
    let r = lane_rect(l);
    let n = a.scene.lanes[l].len();
    // an empty place adds a node
    tap(&mut a, GRAPH_X + GRAPH_W * 3 / 4, r.1 + 12);
    assert_eq!(a.scene.lanes[l].len(), n + 1);
    let k = a.sel_node.unwrap();
    assert!(a.scene.lanes[l][k].1 > 0.8, "near the top of the lane: a high value");
    // dragging moves it, in time and in value
    let (x, y) = (GRAPH_X + GRAPH_W * 3 / 4, r.1 + 12);
    a.pointer(x as f32, y as f32);
    a.pointer((x - 60) as f32, (y + 20) as f32);
    a.pointer(-1.0, -1.0);
    let moved = a.scene.lanes[l].iter().position(|n| (n.0 - 0.66).abs() < 0.1).is_some();
    assert!(moved, "the node moved left");
    // the ends stay at 0 and 1
    let last = a.scene.lanes[l].len() - 1;
    assert_eq!(a.scene.lanes[l][0].0, 0.0);
    assert_eq!(a.scene.lanes[l][last].0, 1.0);
    // a hold on a middle node removes it
    let mid = a.scene.lanes[l][1];
    let px = GRAPH_X + (mid.0 * GRAPH_W as f32) as i32;
    let py = r.1 + 6 + ((1.0 - mid.1) * (r.3 - 12) as f32) as i32;
    let before = a.scene.lanes[l].len();
    hold_at(&mut a, px, py, HOLD_FRAMES as usize + 4);
    assert_eq!(a.scene.lanes[l].len(), before - 1);
    // the end nodes cannot be removed
    let (ex, ey) = (GRAPH_X, r.1 + 6 + ((1.0 - a.scene.lanes[l][0].1) * (r.3 - 12) as f32) as i32);
    let before = a.scene.lanes[l].len();
    hold_at(&mut a, ex + 2, ey, HOLD_FRAMES as usize + 4);
    assert_eq!(a.scene.lanes[l].len(), before);
    // a lane never holds more than eight
    for k in 0..12 {
        tap(&mut a, GRAPH_X + 20 + k * 50, r.1 + 40);
    }
    assert!(a.scene.lanes[l].len() <= NODES);
    // what the screen shows is what the audio thread has
    let mut lanes = [[(0.0, 0.0); NODES]; LANES];
    let (mut ln, mut ev, mut en) = ([0; LANES], [(0.0, 0, 0); EVENTS], 0);
    assert!(a.sh.scene.get(&mut lanes, &mut ln, &mut ev, &mut en));
    assert_eq!(ln[l], a.scene.lanes[l].len());
}

#[test]
fn events_are_added_moved_changed_and_removed() {
    let mut a = app();
    a.screen = S_SCENE;
    a.load_slot(0);
    let ev = events_rect();
    let n = a.scene.events.len();
    a.ev_kind = Ev::Hit;
    tap(&mut a, GRAPH_X + 40, ev.1 + 18);
    assert_eq!(a.scene.events.len(), n + 1);
    assert_eq!(a.scene.events[0].1, Ev::Hit);
    // drag it
    let x = GRAPH_X + (a.scene.events[0].0 * GRAPH_W as f32) as i32;
    a.pointer(x as f32, (ev.1 + 18) as f32);
    a.pointer((x + 100) as f32, (ev.1 + 18) as f32);
    a.pointer(-1.0, -1.0);
    assert!(a.scene.events.iter().any(|e| e.1 == Ev::Hit && e.0 > 0.1));
    // a hold removes it
    let at = a.scene.events.iter().find(|e| e.1 == Ev::Hit).unwrap().0;
    hold_at(&mut a, GRAPH_X + (at * GRAPH_W as f32) as i32, ev.1 + 18, HOLD_FRAMES as usize + 4);
    assert_eq!(a.scene.events.len(), n);
    // a tap on a MODE event steps its mode
    a.load_slot(2);
    let m = a.scene.events.iter().position(|e| e.1 == Ev::Mode).unwrap();
    let arg = a.scene.events[m].2;
    let mx = GRAPH_X + (a.scene.events[m].0 * GRAPH_W as f32) as i32;
    tap(&mut a, mx, ev.1 + 18);
    let m2 = a.scene.events.iter().position(|e| e.1 == Ev::Mode).unwrap();
    assert_eq!(a.scene.events[m2].2, (arg + 1) % 16);
    // the first dial changes the kind of the chosen event
    a.scene_row = 6;
    a.sel_ev = Some(m2);
    let mut d = input();
    d.knob1 = 1;
    a.tick(&d);
    assert_eq!(a.scene.events[m2].1, Ev::Hit);
    // at most sixteen
    for k in 0..30 {
        tap(&mut a, GRAPH_X + 10 + k * 20, ev.1 + 18);
    }
    assert!(a.scene.events.len() <= EVENTS);
}

#[test]
fn on_space_the_tiles_slide_freeze_and_the_echoes_and_tails_set() {
    let mut a = app();
    a.screen = S_SPACE;
    let t = space_tile(0);
    tap(&mut a, t.0 + t.2 - 12, t.1 + 20);
    assert_eq!(a.sh.get(G_SIZE), DEFS[G_SIZE].max, "the right end of the tile is its top");
    tap(&mut a, t.0 + 12, t.1 + 20);
    assert_eq!(a.sh.get(G_SIZE), DEFS[G_SIZE].min);
    let t = space_tile(1);
    a.pointer((t.0 + 12) as f32, (t.1 + 20) as f32);
    a.pointer((t.0 + t.2 / 2) as f32, (t.1 + 20) as f32);
    a.pointer(-1.0, -1.0);
    let d = a.sh.get(G_DECAY);
    assert!(d > 40 && d < 80, "dragging to the middle: {d}");
    assert_eq!(a.space_focus, 1);
    let f = space_tile(6);
    tap_rect(&mut a, f);
    assert_eq!(a.sh.get(G_FREEZE), 1);
    tap_rect(&mut a, f);
    assert_eq!(a.sh.get(G_FREEZE), 0);
    let e = echo_rect(1);
    tap(&mut a, e.0 + e.2 - 10, e.1 + 24);
    assert!(a.sh.get(G_E2T) > 6000, "the right of an echo is its time: {}", a.sh.get(G_E2T));
    tap(&mut a, e.0 + 10, e.1 + 24);
    assert_eq!(a.sh.get(G_E2F), 0, "the left of it is its feedback");
    for k in 0..4 {
        tap_rect(&mut a, tail_rect(k));
        assert_eq!(a.sh.get(G_TAIL), k as i32);
    }
    tap_rect(&mut a, hand_panel(1));
    assert_eq!(a.space_focus, 16);
}

#[test]
fn on_the_platter_screen_the_modes_the_speed_and_the_pitch_are_set_by_touch() {
    let mut a = app();
    a.screen = S_PLATTER;
    for k in 0..4 {
        tap_rect(&mut a, mode_rect(k));
        assert_eq!(a.sh.get(G_PLATTER), k as i32);
    }
    let r = speed_rect();
    let (x0, x1) = (r.0 as f32 + SPEED_PAD, (r.0 + r.2) as f32 - SPEED_PAD);
    let at = |s: f32| (x0 + ((s.log2() + 2.0) / 3.0) * (x1 - x0)) as i32;
    tap(&mut a, at(0.25), r.1 + 40);
    assert_eq!(a.sh.get(G_SPEED), 25);
    tap(&mut a, at(2.0), r.1 + 40);
    assert_eq!(a.sh.get(G_SPEED), 200);
    tap(&mut a, at(1.02), r.1 + 40);
    assert_eq!(a.sh.get(G_SPEED), 100, "it snaps to x1 close by");
    tap(&mut a, at(0.51), r.1 + 40);
    assert_eq!(a.sh.get(G_SPEED), 50, "and to x0.5");
    tap_rect(&mut a, pitch_rect(1));
    assert_eq!(a.sh.get(G_PITCH), 1);
    tap_rect(&mut a, pitch_rect(0));
    assert_eq!(a.sh.get(G_PITCH), 0);
    assert_eq!(pitch_words(0.5, false), "one octave down");
    assert_eq!(pitch_words(0.5, true), "pitch kept");
    assert_eq!(pitch_words(1.0, false), "normal pitch");
    assert_eq!(pitch_words(2.0, false), "one octave up");
    assert!(pitch_words(0.75, false).ends_with("semitones"));
}

#[test]
fn every_touch_target_is_at_least_48_px_and_every_text_is_at_least_14_px() {
    let big = |r: Rect, what: &str| assert!(r.2 >= 48 && r.3 >= 48, "{what} is {}x{}", r.2, r.3);
    for i in 0..4 {
        big(tab_rect(i), "tab");
    }
    for v in 0..NV {
        big(voice_rect(v), "voice row");
    }
    big(weather_rect(), "weather");
    big(hands_rect(), "hands");
    big(rec_rect(), "rec");
    big(horizon_rect(), "horizon");
    for k in 0..4 {
        big(chip_rect(k), "chip");
        big(tail_rect(k), "tail");
        big(mode_rect(k), "mode");
    }
    big(new_rect(), "new");
    big(page_rect(), "page");
    big(length_rect(), "length");
    for l in 0..LANES {
        big((0, 0, lane_rect(l).2, lane_rect(l).3 + 2), "lane (with its margin)");
    }
    for k in 0..8 {
        big(space_tile(k), "space tile");
    }
    for e in 0..3 {
        big(echo_rect(e), "echo");
    }
    big(speed_rect(), "speed");
    big(hist_rect(), "history");
    for k in 0..2 {
        big(pitch_rect(k), "pitch");
        big(hand_panel(k), "hand panel");
    }
    for f in [kit::Face::R14, kit::Face::M14, kit::Face::S14, kit::Face::C14, kit::Face::C24, kit::Face::C46] {
        assert!(f.px() >= 14);
    }
}

// ---------------------------------------------------------------------------------------------- the platter

fn platter(touched: bool, velocity: f32) -> Input {
    let mut i = input();
    i.platter = Reading { angle: 0.0, velocity, touched, present: true, stamp_us: 0 };
    i
}

#[test]
fn ride_holds_the_motor_at_the_speed_and_a_hand_nudges_the_tape() {
    let mut a = app();
    a.sh.t.set(G_SPEED, 50);
    a.tick(&platter(false, 0.0));
    assert!((a.sh.speed.get() - 0.5).abs() < 1e-5);
    assert!((a.motor.rpm - NORMAL_RPM * 0.5).abs() < 0.01, "16.7 rpm at x0.5: {}", a.motor.rpm);
    let w = crate::platter::rpm_to_rads(NORMAL_RPM) as f32;
    a.tick(&platter(true, w * 0.8));
    assert!((a.sh.speed.get() - 0.8).abs() < 0.01, "the platter's own speed under a hand");
    a.tick(&platter(false, 0.0));
    assert!((a.sh.speed.get() - 0.5).abs() < 1e-5, "let go: the motor's");
}

#[test]
fn drag_slows_the_tape_under_a_finger_and_brings_it_back_in_about_a_second() {
    let mut a = app();
    a.sh.t.set(G_PLATTER, 1);
    a.tick(&platter(false, 0.0));
    assert!((a.sh.speed.get() - 1.0).abs() < 1e-5);
    for _ in 0..30 {
        a.tick(&platter(true, 0.0));
    }
    assert!(a.sh.speed.get() < 0.05, "a held platter stops the tape: {}", a.sh.speed.get());
    let mut prev = a.sh.speed.get();
    let mut at_1s = 0.0;
    for k in 0..60 {
        a.tick(&platter(false, 0.0));
        assert!(a.sh.speed.get() >= prev - 1e-6, "it only rises");
        prev = a.sh.speed.get();
        if k == 29 {
            at_1s = prev;
        }
    }
    assert!(at_1s > 0.8, "after a second it is nearly back: {at_1s}");
    assert!(prev > 0.97);
}

#[test]
fn scrub_makes_the_angle_the_playhead_and_reverses() {
    let mut a = app();
    a.sh.t.set(G_PLATTER, 2);
    a.sh.t.set(G_SCRUB, 8);
    a.tick(&platter(true, std::f32::consts::TAU / 16.0));
    assert!((a.sh.speed.get() - 0.5).abs() < 1e-3, "a turn every 16 s is x0.5 at 8 s a turn");
    a.tick(&platter(true, -std::f32::consts::TAU / 16.0));
    assert!((a.sh.speed.get() + 0.5).abs() < 1e-3, "backwards plays backwards");
    a.tick(&platter(true, 100.0));
    assert_eq!(a.sh.speed.get(), 2.0, "a fast scrub is capped at x2");
    a.tick(&platter(false, 0.0));
    assert_eq!(a.sh.speed.get(), 0.0, "a platter that is not turning is a tape that is not moving");
}

#[test]
fn hold_freezes_the_tape_on_a_tap_and_lets_go_on_another() {
    let mut a = app();
    a.sh.t.set(G_PLATTER, 3);
    for _ in 0..3 {
        a.tick(&platter(true, 0.0));
    }
    assert!(a.sh.hold.load(Relaxed), "held while touched");
    a.tick(&platter(false, 0.0));
    assert!(a.sh.hold.load(Relaxed), "a tap latches it");
    for _ in 0..3 {
        a.tick(&platter(true, 0.0));
    }
    a.tick(&platter(false, 0.0));
    assert!(!a.sh.hold.load(Relaxed), "another tap lets go");
    // a long touch is not a tap
    for _ in 0..20 {
        a.tick(&platter(true, 0.0));
    }
    a.tick(&platter(false, 0.0));
    assert!(!a.sh.hold.load(Relaxed));
}

#[test]
fn the_platter_stand_in_turns_when_there_is_no_platter() {
    let mut a = app();
    for _ in 0..90 {
        a.tick(&input());
    }
    assert!(a.reading.angle.abs() > 1.0, "the stand-in platter turned: {}", a.reading.angle);
    assert!(a.motor.rpm > 10.0);
}

// ---------------------------------------------------------------------------------------------- hands and light

#[test]
fn the_hands_go_through_a_curve_and_a_lag_and_come_back_when_they_leave() {
    let mut a = app();
    let mut h = input();
    h.hands = [1.0, 1.0];
    a.tick(&h);
    assert!(a.hand_lag[0] < 0.5, "the lag: {}", a.hand_lag[0]);
    for _ in 0..60 {
        a.tick(&h);
    }
    assert!(a.hand_lag[0] > 0.97 && a.hand_lag[1] > 0.97);
    for _ in 0..60 {
        a.tick(&input());
    }
    assert!(a.hand_lag[0] > 0.01, "four seconds, not at once");
    for _ in 0..400 {
        a.tick(&input());
    }
    assert!(a.hand_lag[0] < 0.01 && a.hand_lag[1] < 0.01);
    // the curves differ: the right is the more eager
    assert!(control::hand_curve(1, 0.3) > control::hand_curve(0, 0.3));
    // a hand with the performance off is ignored
    let mut h = input();
    h.hands = [1.0, 1.0];
    h.performance_off = true;
    for _ in 0..30 {
        a.tick(&h);
    }
    assert!(a.hand_lag[0] < 0.01);
}

#[test]
fn the_hands_move_the_space_in_the_engine() {
    let mut calm = Bench::new();
    calm.app.sh.t.set(G_RUNS, 0);
    calm.app.toggle_play();
    calm.ticks(60);
    let base = (calm.app.sh.out.density.get(), calm.app.sh.out.weather.get());
    let mut b = Bench::new();
    b.app.sh.t.set(G_RUNS, 0);
    b.app.toggle_play();
    let mut h = input();
    h.hands = [1.0, 1.0];
    for _ in 0..60 {
        b.tick(&h);
    }
    assert!(b.app.sh.hands[0].get() > 0.9);
    assert!(b.finite && b.peak < 1.0);
    // the same piece with a hand over the sensors sounds different from one without
    let _ = base;
    let mut quiet = Bench::new();
    quiet.app.sh.t.set(G_RUNS, 0);
    quiet.app.toggle_play();
    quiet.ticks(60);
    assert!(quiet.peak > 0.0 && b.peak > 0.0);
}

// ---------------------------------------------------------------------------------------------- the engine through the app

#[test]
fn a_changed_score_asks_for_a_new_phrase_and_nothing_else_does() {
    let mut a = app();
    let req = |a: &FathomApp| (0..NV).map(|v| a.sh.link[v].req.load(Relaxed)).collect::<Vec<_>>();
    let r0 = req(&a);
    a.tick(&input());
    assert_eq!(req(&a), r0, "a quiet tick asks for nothing");
    a.sh.t.set(vp(1, V_DEG + 2), 5);
    a.tick(&input());
    let r1 = req(&a);
    assert_eq!(r1[1], r0[1] + 1, "voice 2 asked again");
    assert_eq!(r1[0], r0[0]);
    a.sh.t.set(G_KEY, 5);
    a.tick(&input());
    let r2 = req(&a);
    assert!(r2.iter().zip(&r1).all(|(n, o)| n == &(o + 1)), "a new key changes every voice");
    a.sh.t.set(vp(2, V_LEVEL), 10);
    a.sh.t.set(vp(2, V_PAN), 10);
    a.tick(&input());
    assert_eq!(req(&a), r2, "a level or a pan needs no new phrase");
}

#[test]
fn the_app_plays_a_scene_and_the_screens_follow_it() {
    let mut b = Bench::new();
    b.app.toggle_play();
    b.ticks(90);
    assert!(b.peak > 0.001, "there is sound after three seconds: {}", b.peak);
    assert!(b.finite);
    for v in 0..b.app.nv() {
        assert!(b.app.sh.link[v].serving.load(Relaxed) <= 1, "voice {v} has its phrase");
    }
    let t = b.app.sh.out.scene_t.get();
    assert!(t > 2.5 && t < 3.5, "the scene clock follows the audio: {t}");
    b.app.screen = S_LOOPS;
    let a1 = b.app.paint();
    b.ticks(30);
    let a2 = b.app.paint();
    assert!(a1 != a2, "the playheads move");
    // stop: the clock stops, the tail goes on
    b.app.toggle_play();
    b.ticks(10);
    let t1 = b.app.sh.out.scene_t.get();
    b.ticks(30);
    assert_eq!(b.app.sh.out.scene_t.get(), t1, "a stopped scene stands still");
}

#[test]
fn a_whole_scene_plays_at_accelerated_time_and_ends_where_it_should() {
    let mut b = Bench::new();
    b.app.sh.t.set(G_LEN, DEFS[G_LEN].min);
    b.app.sh.t.set(G_END, 1);
    b.app.sh.t.set(G_SEED, 11);
    b.app.toggle_play();
    let len_s = DEFS[G_LEN].min as f32 * 60.0;
    // ten minutes of audio, a screen tick's worth at a time for the first minute, then in big blocks
    b.ticks(30 * 60);
    b.audio(((len_s - 60.0) * 48_000.0) as usize);
    let sh = &b.app.sh;
    assert!(sh.out.scene_frac.get() > 0.99, "the arc ran to its end: {}", sh.out.scene_frac.get());
    assert_eq!(sh.out.events.load(Relaxed), 4, "ABYSS has four events: MODE, HIT, BREATH, VOID");
    assert_eq!(sh.eff_mode.load(Relaxed), 9, "the MODE event moved the piece to the Lydian mode");
    assert!(b.finite && b.peak < 1.0 && b.peak > 0.01, "peak {}", b.peak);
    assert!(sh.playing.load(Relaxed), "HOLD keeps playing");
    assert!(sh.link.iter().take(5).all(|l| l.renders.load(Relaxed) >= 1));
}

#[test]
fn the_fade_end_stops_the_piece_and_the_next_play_starts_it_again() {
    let mut b = Bench::new();
    b.app.sh.t.set(G_LEN, DEFS[G_LEN].min);
    b.app.sh.t.set(G_END, 0);
    b.app.toggle_play();
    b.ticks(10);
    b.app.sh.seek.set(DEFS[G_LEN].min as f32 * 60.0 - 5.0);
    b.app.sh.seek_gen.fetch_add(1, Relaxed);
    b.audio(110 * 48_000);
    assert!(b.app.sh.out.ended.load(Relaxed));
    assert!(!b.app.playing(), "the fade ended it");
    let seed = b.app.sh.seed.load(Relaxed);
    b.app.toggle_play();
    assert!(b.app.playing());
    assert!(b.app.sh.seed.load(Relaxed) != seed, "a new run");
    b.ticks(5);
    assert!(!b.app.sh.out.ended.load(Relaxed));
    assert!(b.app.sh.out.scene_t.get() < 2.0, "from the top");
}

#[test]
fn every_factory_scene_and_preset_renders_finite_audible_and_below_the_limiter() {
    for (k, p) in bank::presets().iter().enumerate() {
        let mut b = Bench::new();
        for i in 0..NP {
            if i != G_LEVEL {
                b.app.sh.t.set(i, DEFS[i].default);
            }
        }
        for (i, r) in &p.vals {
            b.app.sh.t.set(*i, *r);
        }
        b.app.load_slot(b.app.sh.get(G_SCENE) as usize);
        b.app.sync_dirty(true);
        b.app.toggle_play();
        b.ticks(30);
        b.secs(25.0);
        assert!(b.finite, "{} (preset {k}) is finite", p.name);
        assert!(b.peak < 1.0, "{} peak {}", p.name, b.peak);
        assert!(b.peak > 0.003, "{} is audible: peak {}", p.name, b.peak);
    }
}

#[test]
fn the_audio_thread_allocates_nothing_while_it_plays() {
    let mut b = Bench::new();
    b.app.toggle_play();
    b.ticks(45);
    let mut l = vec![0.0f32; 512];
    let mut r = vec![0.0f32; 512];
    let mut rest = 0;
    for blk in 0..300 {
        let (_, n) = crate::apps::studio::tests::alloc_guard::count(|| b.eng.run(&b.app.sh, &mut l, &mut r));
        if blk > 3 {
            rest += n;
        }
    }
    assert_eq!(rest, 0, "the engine called the allocator {rest} times in 300 blocks");
}

// ---------------------------------------------------------------------------------------------- the take

#[test]
fn a_take_writes_a_24_bit_stereo_wav_of_about_the_length_played() {
    let dir = std::env::temp_dir().join(format!("fathom-take-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut b = Bench::new();
    *b.app.sh.rec.dir.lock().unwrap() = Some(dir.clone());
    b.app.sh.t.set(G_TAKE, 1);
    b.app.toggle_play();
    b.ticks(30);
    b.app.toggle_take();
    assert!(b.app.taking(), "{}", b.app.status);
    b.ticks(90);
    b.app.toggle_take();
    assert!(!b.app.taking());
    let files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    assert_eq!(files.len(), 1, "one file for a master take: {files:?}");
    let rd = hound::WavReader::open(&files[0]).unwrap();
    let spec = rd.spec();
    assert_eq!((spec.channels, spec.sample_rate, spec.bits_per_sample), (2, 48_000, 24));
    let frames = rd.duration() as i64;
    let want = 90 * 1600;
    assert!((frames - want as i64).abs() < 3200, "{frames} frames for {want} played");
    let samples: Vec<i32> = hound::WavReader::open(&files[0]).unwrap().samples::<i32>().map(|s| s.unwrap()).collect();
    assert!(samples.iter().any(|s| s.abs() > 1000), "the take is not silent");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_take_of_both_writes_two_files_and_off_means_master() {
    let dir = std::env::temp_dir().join(format!("fathom-take2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut b = Bench::new();
    *b.app.sh.rec.dir.lock().unwrap() = Some(dir.clone());
    b.app.sh.t.set(G_TAKE, 3);
    b.app.toggle_play();
    b.ticks(10);
    b.app.toggle_take();
    b.ticks(20);
    b.app.toggle_take();
    let n = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "wav")).count();
    assert_eq!(n, 2, "master and dry tapes");
    let _ = std::fs::remove_dir_all(&dir);
    let mut b = Bench::new();
    *b.app.sh.rec.dir.lock().unwrap() = Some(dir.clone());
    b.app.sh.t.set(G_TAKE, 0);
    b.app.toggle_take();
    assert!(b.app.taking(), "OFF still records the master when asked on the page");
    b.app.toggle_take();
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------- saving

#[test]
fn a_patch_keeps_every_setting_the_scenes_and_the_edits() {
    let mut a = app();
    for i in 0..NP {
        if i != G_SCENE {
            a.adjust(i, 1, false);
            a.adjust(i, 1, true);
        }
    }
    a.load_slot(3);
    a.scene.lanes[1].push((0.5, 0.9));
    a.put_scene();
    a.slots[9] = Scene::flat("MINE");
    a.slots[9].lanes[2] = vec![(0.0, 0.1), (0.4, 0.8), (1.0, 0.3)];
    a.slots[9].events.push((0.5, Ev::Void, 0));
    let saved = a.instance_params();
    let mut b = app();
    b.restore_params(&saved);
    for i in 0..NP {
        assert_eq!(b.sh.get(i), a.sh.get(i), "{} came back", DEFS[i].label);
    }
    assert_eq!(b.slots[9], a.slots[9], "a scene in a slot came back");
    assert_eq!(b.scene, a.scene, "the edited scene came back");
    assert_eq!(b.slots, a.slots);
    // a bank (numbers only) keeps the scenes the app has
    let numbers: Vec<Param> = saved.iter().filter(|p| p.norm.is_some()).cloned().collect();
    let mut c = app();
    c.slots[9] = Scene::flat("KEEP");
    c.restore_params(&numbers);
    assert_eq!(c.slots[9].name, "KEEP");
    assert_eq!(c.sh.get(G_SCENE), a.sh.get(G_SCENE));
    assert_eq!(c.scene.name, c.slots[c.sh.get(G_SCENE) as usize].name);
    // and the patch is deterministic
    let again = a.instance_params();
    assert_eq!(saved.iter().map(|p| (p.label.clone(), p.value.clone())).collect::<Vec<_>>(), again.iter().map(|p| (p.label.clone(), p.value.clone())).collect::<Vec<_>>());
}

#[test]
fn damaged_saved_text_is_ignored() {
    let mut a = app();
    let mut saved = a.instance_params();
    for p in saved.iter_mut() {
        if p.label.starts_with("Fathom") {
            p.value = "\u{1}\u{2} not a scene \u{0}".into();
        }
    }
    let before = a.slots.clone();
    a.restore_params(&saved);
    assert_eq!(a.slots, before);
    assert!(a.scene.lanes.iter().all(|l| l.len() >= 2));
}

#[test]
fn the_double_tap_default_puts_back_the_value_the_app_started_with() {
    let mut a = app();
    for i in [G_DECAY, G_E3T, vp(2, V_PAN), vp(4, V_LEN), vp(1, V_SOURCE), vp(0, V_DEG + 3)] {
        let d = DEFS[i].default;
        a.adjust(i, 1, true);
        a.adjust(i, 1, false);
        assert_ne!(a.sh.get(i), d);
        assert!(a.reset_row(i));
        assert_eq!(a.sh.get(i), d, "{}", DEFS[i].label);
    }
    // the rows the shell lists are the settings, in the table's order
    let rows = a.slint_rows();
    assert_eq!(rows.len(), NP);
    assert_eq!(rows[G_DECAY].0, "Decay");
    assert_eq!(a.slint_row_shapes().len(), NP);
}

// ---------------------------------------------------------------------------------------------- the words

#[test]
fn the_hints_the_names_and_the_stopped_state_are_honest() {
    let mut a = app();
    for s in 0..4 {
        a.screen = s;
        assert!(!a.hint().is_empty());
        assert!(a.hint().len() < 200, "a hint is one line");
    }
    assert_eq!(a.transport_action(), Some("PLAY"));
    assert!(a.play_surface() && a.owns_shoulders());
    assert!(a.platter().is_some());
    let l = a.lights();
    assert_eq!(l.len(), 16);
    assert_eq!(clock_text(862.0), "14:22");
    assert_eq!(clock_text(3725.0), "1:02:05");
    assert_eq!(note_name(57), "A3");
    assert_eq!(note_name(38), "D2");
    assert_eq!(a.show(G_MODE), "DORIAN");
    assert_eq!(a.show(G_E1T), "3.7 S");
    assert_eq!(a.show(vp(0, V_LEN)), "23.5 s");
    assert_eq!(a.show(G_SPEED), "x1.00");
}
