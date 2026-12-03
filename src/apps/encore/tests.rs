//! Encore as the player meets it: silence on opening, the pads (grab, release, tap to mute, play, KEEP), the hands,
//! the stick, touch, the settings, saving, the SNAP, the play modes, the pictures and the sizes of everything on them.

use super::engine::Engine;
use super::engine_tests::SR;
use super::modes::{self, Surface, Touch, M_FLUX, M_GLIDE, M_PADS, M_STRUM};
use super::*;
use crate::note_bus::NoteOut;
use crate::snap_input::{Key, Script};

pub(crate) struct Rig {
    pub app: EncoreApp,
    pub eng: Box<Engine>,
    pub outs: [NoteOut; LANES],
    l: Vec<f32>,
    r: Vec<f32>,
    pub peak: f32,
}

impl Rig {
    /// The app as it opens, at 120 BPM (a bar is 120 frames of the screen).
    pub(crate) fn new() -> Rig {
        let app = EncoreApp::bare(Arc::new(Clock::new()));
        app.sh.t.set(P_TEMPO, 120);
        Rig { app, eng: Engine::new(SR), outs: std::array::from_fn(|_| NoteOut::detached()), l: vec![0.0; 200], r: vec![0.0; 200], peak: 0.0 }
    }
    /// An empty band (no starter loops).
    pub(crate) fn empty() -> Rig {
        let mut r = Rig::new();
        r.app.sh.t.set(P_BAND, 0);
        r.app.load_band();
        r
    }
    /// One frame of the screen and its 800 samples of audio.
    pub(crate) fn frame(&mut self, input: &Input) {
        self.app.tick(input);
        self.audio();
    }
    fn audio(&mut self) {
        for _ in 0..4 {
            let snap = self.app.transport.snap();
            self.eng.run(&self.app.sh, &snap, &mut self.outs, None, [&[]; LANES], &mut self.l, &mut self.r);
            for i in 0..200 {
                self.peak = self.peak.max(self.l[i].abs()).max(self.r[i].abs());
            }
            self.app.transport.end_block(200, SR);
        }
    }
    pub(crate) fn frames(&mut self, n: usize, input: &Input) {
        for _ in 0..n {
            self.frame(input);
        }
    }
    pub(crate) fn idle(&mut self, n: usize) {
        self.frames(n, &Input::default());
    }
    /// Frames with no input until the engine's count is `ticks` past a bar line.
    pub(crate) fn to_bar_plus(&mut self, ticks: i64) {
        loop {
            let phase = self.eng.now().rem_euclid(BAR_TICKS);
            if phase >= ticks && phase < ticks + 16 {
                return;
            }
            self.idle(1);
        }
    }
    /// A touch at (x, y) held for `n` frames, then lifted.
    pub(crate) fn touch(&mut self, x: f32, y: f32, n: usize) {
        self.app.pointer(x, y);
        self.idle(n);
        self.app.pointer(-1.0, -1.0);
        self.idle(1);
    }
    pub(crate) fn held(&self, lane: usize) -> Vec<u8> {
        (0..128u8).filter(|n| self.app.sh.keys[lane][*n as usize].load(Relaxed) > 0).collect()
    }
    pub(crate) fn lp(&self, lane: usize) -> Loop {
        self.app.sh.loops[lane].load()
    }
}

pub(crate) fn pads(list: &[usize]) -> Input {
    let mut i = Input::default();
    for p in list {
        i.grid[*p] = true;
        i.pad_pressure[*p] = 0.7;
    }
    i
}

fn lit(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 60).count()
}

#[test]
fn it_opens_silent_with_a_starter_band_that_plays_only_after_play() {
    let mut r = Rig::new();
    assert!(!r.lp(0).is_empty() && !r.lp(1).is_empty() && !r.lp(2).is_empty(), "the starter band is loaded");
    assert!(r.lp(3).is_empty(), "the lead lane is left for the player");
    r.idle(300);
    assert_eq!(r.peak, 0.0, "nothing sounds until the player does something");
    assert_eq!(r.app.running(), Some(false));
    r.app.toggle_running();
    r.idle(240);
    assert!(r.peak > 0.05, "PLAY starts the band (peak {})", r.peak);
    assert!(r.peak <= 0.892, "under the limiter's ceiling ({})", r.peak);
    r.app.toggle_running();
    r.idle(400);
    r.peak = 0.0;
    r.idle(60);
    assert!(r.peak < 1e-3, "STOP: silence after the tails ({})", r.peak);
}

#[test]
fn holding_a_lane_pad_puts_the_lane_in_your_hands_and_the_play_pads_play_it_in_key() {
    let mut r = Rig::empty();
    assert_eq!(r.app.current, 3);
    // hold lane 2 (pad 1) and press the eight play pads from the lowest (pad 8, bottom-left of the two rows) up
    let order = [8, 9, 10, 11, 4, 5, 6, 7];
    let mut notes = Vec::new();
    for pad in order {
        r.frames(3, &pads(&[1, pad]));
        let held = r.held(1);
        assert_eq!(held.len(), 1, "pad {pad}: one note on the held lane");
        notes.push(held[0] as i32);
        assert!((0..LANES).all(|l| l == 1 || r.held(l).is_empty()), "and on no other lane");
        r.frames(2, &pads(&[1]));
        assert!(r.held(1).is_empty(), "released");
    }
    assert!(notes.windows(2).all(|w| w[1] > w[0]), "the pads rise from the lowest: {notes:?}");
    let (root, scale) = (r.app.sh.get(P_ROOT), r.app.sh.get(P_SCALE) as usize);
    assert!(notes.iter().all(|n| in_scale(*n, root, scale)), "every pad is a note of the key: {notes:?}");
    assert_eq!(notes[0].rem_euclid(12), root, "the lowest pad is the key note");
    assert!(r.peak > 0.02, "and they are heard");
    assert_eq!(r.app.in_hands(), Some(1));
    assert_eq!(r.app.sh.hand_lane.load(Relaxed), 1);
    // let go of the lane: it is no longer in your hands, and it stays the lane the pads play
    r.idle(2);
    assert_eq!(r.app.in_hands(), None);
    assert_eq!(r.app.sh.hand_lane.load(Relaxed), -1);
    assert_eq!(r.app.current, 1);
    assert!(!r.app.sh.mute[1].load(Relaxed), "a hold with playing is not a tap: nothing was muted");
    // a HITS lane plays the eight drum hits
    r.frames(3, &pads(&[0, 8]));
    assert_eq!(r.held(0), vec![HIT_NOTES[0]]);
    r.frames(3, &pads(&[0, 7]));
    assert_eq!(r.held(0), vec![HIT_NOTES[7]]);
}

#[test]
fn a_tap_on_a_lane_pad_mutes_it_and_another_tap_brings_it_back() {
    let mut r = Rig::new();
    r.frames(5, &pads(&[0]));
    r.idle(2);
    assert!(r.app.sh.mute[0].load(Relaxed), "tapped: muted");
    assert_eq!(r.app.current, 3, "a tap does not change the lane the pads play");
    r.frames(5, &pads(&[0]));
    r.idle(2);
    assert!(!r.app.sh.mute[0].load(Relaxed), "tapped again: back in");
    // a long hold is not a tap
    r.frames(TAP_FRAMES as usize + 10, &pads(&[2]));
    r.idle(2);
    assert!(!r.app.sh.mute[2].load(Relaxed));
    assert_eq!(r.app.current, 2);
    // L1 + a lane pad empties the lane; a stick click brings it back
    let mut i = pads(&[1]);
    i.shoulders[0] = true;
    r.frames(3, &i);
    r.idle(3);
    assert!(r.lp(1).is_empty(), "cleared");
    assert!(!r.app.sh.mute[1].load(Relaxed), "and that was not a tap");
    let mut click = Input::default();
    click.stick_click = true;
    r.frame(&click);
    r.idle(3);
    assert!(!r.lp(1).is_empty(), "undo brings the loop back");
}

/// Plays four pads of the current lane a beat apart, from a downbeat, and stops just after the bar ends.
fn play_a_bar(r: &mut Rig, lane_pad: usize) {
    for (k, pad) in [8usize, 10, 9, 11].iter().enumerate() {
        r.frames(10, &pads(&[lane_pad, *pad]));
        r.frames(if k == 3 { 24 } else { 20 }, &pads(&[lane_pad]));
    }
}

#[test]
fn keep_makes_what_was_just_played_the_lanes_loop_and_starts_it_and_the_stick_click_undoes_it() {
    let mut r = Rig::empty();
    r.app.sh.t.set(P_PULL, 100);
    r.idle(30);
    play_a_bar(&mut r, 3);
    assert!(r.lp(3).is_empty());
    // KEEP 1 is the bottom-left pad
    r.frames(2, &pads(&[3, 12]));
    r.frames(4, &pads(&[3]));
    let lp = r.lp(3);
    assert_eq!((lp.bars, lp.n), (1, 4), "one bar, four notes");
    assert_eq!(lp.notes().iter().map(|n| n.at).collect::<Vec<_>>(), vec![0, 96, 192, 288], "on the beats (full timing pull)");
    assert!(r.app.status.starts_with("KEPT 1 BAR ON LEAD: 4 NOTES"), "{}", r.app.status);
    assert_eq!(r.app.running(), Some(true), "a keep starts the band");
    assert_eq!(r.app.bracket, 1);
    // hands off: the loop plays by itself
    r.idle(30);
    r.peak = 0.0;
    r.idle(120);
    assert!(r.peak > 0.02, "the loop is heard with nothing held ({})", r.peak);
    // KEEP with nothing new played in the last bar says so and changes nothing
    r.frames(2, &pads(&[14]));
    r.idle(4);
    assert!(r.app.status.starts_with("KEPT 4 BARS"), "the four bars still hold the take: {}", r.app.status);
    // a stick click undoes the last keep, another the one before
    let mut click = Input::default();
    click.stick_click = true;
    r.frame(&click);
    r.idle(3);
    assert_eq!((r.lp(3).bars, r.lp(3).n), (1, 4), "back to the one-bar loop");
    r.frame(&click);
    r.idle(3);
    assert!(r.lp(3).is_empty(), "and back to the empty lane");
    r.frame(&click);
    assert_eq!(r.app.status, "NOTHING TO UNDO");
    // an empty lane, nothing played for eight bars
    r.app.toggle_running();
    r.idle(8 * 120 + 30);
    r.frames(2, &pads(&[12]));
    r.idle(4);
    assert!(r.app.status.starts_with("NOTHING WAS PLAYED ON LEAD"), "{}", r.app.status);
}

#[test]
fn the_hands_move_the_held_lanes_two_controls_and_keep_keeps_the_movement() {
    let mut r = Rig::empty();
    r.idle(10);
    let mut i = pads(&[2]);
    i.hands = [0.7, 0.0];
    r.frames(6, &i);
    assert_eq!(r.app.sh.hand_lane.load(Relaxed), 2);
    assert!((r.app.sh.out.ctl[2][0].get() - 0.7).abs() < 1e-3, "the left hand is lane 3's TONE");
    assert_eq!(r.app.sh.out.ctl[2][1].get(), -1.0, "the right hand is away");
    assert_eq!(r.app.sh.out.ctl[1][0].get(), -1.0, "no other lane is touched");
    // no lane held: the hands do nothing
    let mut free = Input::default();
    free.hands = [0.9, 0.9];
    r.frames(4, &free);
    assert_eq!(r.app.sh.hand_lane.load(Relaxed), -1);
    assert_eq!(r.app.sh.out.ctl[2][0].get(), -1.0, "released: the lane keeps what it had, the hand no longer moves it");
    assert!(!r.app.sh.mute[2].load(Relaxed), "a hold with a hand over the sensor is not a tap");
    // both hands moving over a bar while lane 3 is held, then KEEP 1
    r.to_bar_plus(0);
    for k in 0..124 {
        let mut i = pads(&[2]);
        i.hands = [0.2 + 0.5 * k as f32 / 124.0, 0.8];
        r.frame(&i);
    }
    r.frames(2, &pads(&[2, 12]));
    r.idle(4);
    let lp = r.lp(2);
    assert!(lp.bars == 1 && lp.n == 0 && lp.has_ctl(0) && lp.has_ctl(1), "the movement alone is the loop: {}", r.app.status);
    // it plays again with nothing held
    r.idle(60);
    assert!(r.app.sh.out.ctl[2][0].get() > 0.15 && (r.app.sh.out.ctl[2][1].get() - 0.8).abs() < 0.02, "left {} right {}", r.app.sh.out.ctl[2][0].get(), r.app.sh.out.ctl[2][1].get());
}

#[test]
fn it_is_playable_with_touch_alone() {
    let mut r = Rig::empty();
    r.idle(20);
    // touch lane 2's ring: it is in your hands and stays there
    r.touch(RING_X as f32, (RING_Y0 + RING_STEP) as f32, 2);
    assert_eq!((r.app.current, r.app.latched, r.app.in_hands()), (1, true, Some(1)));
    // an on-screen play pad plays it
    let (x, y) = pad_cell(0);
    r.app.pointer(x as f32 + 20.0, y as f32 + 20.0);
    r.idle(3);
    assert_eq!(r.held(1), vec![r.app.pad_note(1, 0)]);
    r.app.pointer(-1.0, -1.0);
    r.idle(2);
    assert!(r.held(1).is_empty());
    assert!(r.peak > 0.02);
    // a hand arc is a hand
    r.app.pointer(HAND_X[0] as f32 + 20.0, (HAND_Y + HAND_H / 2) as f32);
    r.idle(4);
    assert!((r.app.sh.out.ctl[1][0].get() - 0.5).abs() < 0.03, "{}", r.app.sh.out.ctl[1][0].get());
    r.app.pointer(-1.0, -1.0);
    r.idle(2);
    assert_eq!(r.app.sh.out.ctl[1][0].get(), -1.0);
    // KEEP 2, MUTE, UNDO and PLAY are buttons (the note was a downbeat; KEEP takes the bars before the last bar line)
    r.to_bar_plus(8);
    r.touch((PX0 + PSTEP + 10) as f32, (KEEP_Y + 10) as f32, 3);
    assert!(r.app.status.starts_with("KEPT 2 BARS ON BASS"), "{}", r.app.status);
    r.touch((PX0 + 10) as f32, (ACT_Y + 10) as f32, 1);
    assert!(r.app.sh.mute[1].load(Relaxed));
    r.touch((PX0 + PSTEP + 10) as f32, (ACT_Y + 10) as f32, 2);
    assert!(r.lp(1).is_empty(), "UNDO");
    assert_eq!(r.app.running(), Some(true));
    r.touch((PLAY.0 + 20) as f32, 20.0, 1);
    assert_eq!(r.app.running(), Some(false), "the PLAY / STOP button");
    // the same ring again lets go
    r.touch(RING_X as f32, (RING_Y0 + RING_STEP) as f32, 1);
    assert_eq!((r.app.latched, r.app.in_hands()), (false, None));
    // MENU opens the sheet, a row is picked and changed, CLOSE closes it
    r.touch((MENU.0 + 20) as f32, 20.0, 1);
    assert!(r.app.menu);
    let (rx, ry, rw, _) = row_rect(6);
    r.touch(rx as f32 + 10.0, ry as f32 + 10.0, 1);
    assert_eq!(r.app.row(), Row::P(lp(1, L_LEVEL)));
    let before = r.app.sh.lane(1, L_LEVEL);
    r.touch((rx + rw - 10) as f32, ry as f32 + 10.0, 1);
    assert_eq!(r.app.sh.lane(1, L_LEVEL), before + 5);
    r.touch((SHEET_CLOSE + 20) as f32, (SHEET_Y + 20) as f32, 1);
    assert!(!r.app.menu);
}

#[test]
fn every_touch_target_is_48_px_or_more_and_none_overlap() {
    for (menu, pads_mode) in [(false, true), (false, false), (true, true)] {
        let hs = hits(menu, 12, pads_mode);
        for h in &hs {
            assert!(h.w >= 48.0 && h.h >= 48.0, "{:?} is {} x {}", h.id, h.w, h.h);
            assert!(h.x >= 0.0 && h.y >= 0.0 && h.x + h.w <= W as f32 && h.y + h.h <= H as f32, "{:?} is off the picture", h.id);
        }
        for (i, a) in hs.iter().enumerate() {
            for b in hs.iter().skip(i + 1) {
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{:?} and {:?} overlap", a.id, b.id);
            }
        }
    }
    for chip in [modes::flux::PAIR_CHIP, modes::flux::HOLD_CHIP] {
        assert!(chip.2 >= 48 && chip.3 >= 48);
    }
    // no face is smaller than 14 px
    use crate::ui_kit::Face;
    for f in [Face::R14, Face::M14, Face::S14, Face::C14, Face::C24, Face::C46] {
        assert!(f.px() >= 14, "{f:?}");
    }
}

#[test]
fn the_settings_list_plays_first_and_every_row_can_be_changed_and_put_back() {
    let mut r = Rig::new();
    let rows = r.app.slint_rows();
    assert_eq!(rows[0].0, "Plays");
    let mut labels: Vec<&String> = rows.iter().map(|x| &x.0).collect();
    labels.sort();
    labels.dedup();
    assert_eq!(labels.len(), rows.len(), "every row has its own name");
    assert_eq!(rows.len(), r.app.slint_row_shapes().len());
    let t = rows.iter().find(|x| x.0 == crate::clock::TRANSPORT_LABEL).expect("a Transport row");
    assert_eq!(t.1, TRANSPORT_ITEMS[0]);
    for l in 0..LANES {
        r.app.sh.t.set(P_LANE, l as i32);
        let all = sheet(l);
        assert_eq!(all.len(), SHEET_ROWS);
        for (i, row) in all.iter().enumerate() {
            r.app.focus = i;
            assert_eq!(r.app.row(), *row);
            if let Row::P(p) = *row {
                if p == P_LANE {
                    continue;
                }
                let was = r.app.sh.get(p);
                r.app.adjust(*row, 1, false);
                if r.app.sh.get(p) == was {
                    r.app.adjust(*row, -1, false);
                }
                assert_ne!(r.app.sh.get(p), was, "{} did not move", DEFS[p].label);
                assert!(!r.app.value(*row).is_empty());
                r.app.reset(*row);
                assert_eq!(r.app.sh.get(p), DEFS[p].default, "{} did not go back", DEFS[p].label);
            }
        }
    }
    // every setting is on the sheet of its lane (or of every lane)
    for p in 0..NP {
        assert!((0..LANES).any(|l| sheet(l).contains(&Row::P(p))), "{} is on no page", DEFS[p].label);
    }
    // the D-pad in the menu: down moves, right changes, SELECT puts back
    let mut r = Rig::new();
    let mut open = Input::default();
    open.shoulder_press[1] = true;
    r.frame(&open);
    assert!(r.app.menu);
    let mut down = Input::default();
    down.navigation_steps = 1;
    r.frames(3, &down);
    assert_eq!(r.app.row(), Row::P(lp(3, L_VOICE)));
    let mut right = Input::default();
    right.knob2 = 1;
    r.frame(&right);
    assert_eq!(r.app.sh.lane(3, L_VOICE), 4);
    let mut sel = Input::default();
    sel.nav_select = true;
    r.frame(&sel);
    assert_eq!(r.app.sh.lane(3, L_VOICE), 3);
}

#[test]
fn a_saved_state_brings_back_the_loops_and_a_preset_brings_its_band() {
    let mut r = Rig::empty();
    r.idle(30);
    play_a_bar(&mut r, 3);
    r.frames(2, &pads(&[3, 12]));
    r.idle(4);
    r.app.sh.t.set(lp(1, L_TONE), 35);
    r.app.sh.t.set(P_PULL, 25);
    let saved = r.app.instance_params();
    let mut other = Rig::new();
    other.app.restore_params(&saved);
    for l in 0..LANES {
        assert_eq!(other.lp(l), r.lp(l), "lane {l}");
    }
    assert_eq!(other.app.sh.lane(1, L_TONE), 35);
    assert_eq!(other.app.sh.get(P_PULL), 25);
    // a factory preset carries settings only: its band is loaded in its key
    let bank = crate::presets::bank::Bank::for_app("encore").expect("the factory bank");
    assert_eq!(bank.presets.len(), bands::PRESETS.len());
    for (i, (name, _, _, _, values)) in bands::PRESETS.iter().enumerate() {
        let mut a = Rig::new();
        let params: Vec<Param> = values.iter().map(|(p, v)| Param { label: DEFS[*p].label.into(), value: String::new(), norm: Some((*v - DEFS[*p].min) as f32 / (DEFS[*p].max - DEFS[*p].min) as f32) }).collect();
        a.app.restore_params(&params);
        for (p, v) in values.iter() {
            assert_eq!(a.app.sh.get(*p), *v, "{name}: {}", DEFS[*p].label);
        }
        let (root, scale) = (a.app.sh.get(P_ROOT), a.app.sh.get(P_SCALE) as usize);
        for l in 1..3 {
            assert!(a.lp(l).notes().iter().all(|n| in_scale(n.note as i32, root, scale)), "{name}: lane {} is in key", l + 1);
        }
        a.idle(120);
        assert_eq!(a.peak, 0.0, "{name}: silent until PLAY");
        if i < 5 {
            a.app.toggle_running();
            a.idle(8 * 130);
            assert!(a.peak > 0.03 && a.peak <= 0.892, "{name}: plays, under the ceiling (peak {})", a.peak);
        }
    }
}

/// `PORTAMAX_WRITE_ENCORE_BANK=1 cargo test --release --lib apps::encore::tests::the_factory_bank` writes the file.
#[test]
fn the_factory_bank_is_the_table_in_bands_rs() {
    let norm = |p: usize, v: i32| ((v - DEFS[p].min) as f64 / (DEFS[p].max - DEFS[p].min) as f64 * 1e6).round() / 1e6;
    let init: serde_json::Map<String, serde_json::Value> = (0..NP).filter(|p| *p != P_LANE).map(|p| (DEFS[p].label.to_string(), serde_json::json!(norm(p, DEFS[p].default)))).collect();
    let presets: Vec<serde_json::Value> = bands::PRESETS
        .iter()
        .map(|(name, cat, ch, purpose, values)| {
            let vals: serde_json::Map<String, serde_json::Value> = values.iter().map(|(p, v)| (DEFS[*p].label.to_string(), serde_json::json!(norm(*p, *v)))).collect();
            serde_json::json!({"name": name, "category": cat, "character": ch, "purpose": purpose, "values": vals})
        })
        .collect();
    let bank = serde_json::json!({"app": ID, "categories": bands::CATEGORIES, "init": init, "presets": presets});
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/encore.json");
    if std::env::var("PORTAMAX_WRITE_ENCORE_BANK").is_ok() {
        std::fs::write(path, serde_json::to_string_pretty(&bank).unwrap() + "\n").unwrap();
    }
    let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).expect("assets/presets/encore.json")).unwrap();
    assert_eq!(file, bank, "assets/presets/encore.json is out of date: write it again (see this test's comment)");
}

#[test]
fn a_new_key_moves_every_scale_lanes_loop_into_it() {
    let mut r = Rig::new();
    let before = r.lp(1);
    r.app.adjust(Row::P(P_ROOT), 1, false);
    r.app.adjust(Row::P(P_ROOT), 1, false);
    let (root, scale) = (r.app.sh.get(P_ROOT), r.app.sh.get(P_SCALE) as usize);
    let after = r.lp(1);
    assert_eq!(after.n, before.n);
    assert!(after.notes().iter().all(|n| in_scale(n.note as i32, root, scale)));
    assert!(after.notes().iter().zip(before.notes()).all(|(a, b)| (a.note as i32 - b.note as i32 - 2).abs() <= 1 && a.at == b.at), "moved up with the key");
    assert_eq!(r.lp(0), bands::render(1, 0, true, 0, 0), "the drum lane is left alone");
    r.app.adjust(Row::P(P_SCALE), 1, false);
    let scale = r.app.sh.get(P_SCALE) as usize;
    assert!(r.lp(2).notes().iter().all(|n| in_scale(n.note as i32, root, scale)));
}

#[test]
fn the_pictures_are_the_right_size_and_show_something() {
    let mut r = Rig::new();
    r.app.toggle_running();
    r.frames(100, &pads(&[1, 9]));
    for (what, lo) in [("main", 6000usize), ("menu", 3000)] {
        r.app.menu = what == "menu";
        let px = r.app.paint();
        assert_eq!(px.len(), (W * H * 4) as usize);
        let n = lit(&px);
        assert!(n > lo && n < (W * H) as usize * 6 / 10, "{what}: {n} lit pixels");
    }
    r.app.menu = false;
    for mode in 1..modes::MODE_NAMES.len() as i32 {
        r.app.sh.t.set(lp(r.app.current, L_MODE), mode);
        r.idle(2);
        let n = lit(&r.app.paint());
        assert!(n > 5000, "mode {mode}: {n} lit pixels");
    }
    r.app.layout = snap::SNAP;
    for view in 0..2 {
        r.app.snap.view = view;
        let px = r.app.paint();
        assert_eq!(px.len(), (snap::SNAP_W * snap::SNAP_H * 4) as usize);
        assert!(lit(&px) > 1500, "SNAP view {view}");
    }
    assert!(matches!(r.app.slint_extra(), SlintExtra::Screen(s) if s.width == 320 && s.height == 240));
    // the pad lights say what the pads are
    r.app.layout = snap::ROVE;
    r.frame(&pads(&[1]));
    let lights = r.app.lights();
    assert_eq!(lights[1], crate::led_output::PadColor::Green, "the held lane");
    assert_eq!(lights[0], crate::led_output::PadColor::Blue, "a lane with a loop");
    assert_eq!(lights[3], crate::led_output::PadColor::Off, "an empty lane");
}

#[test]
fn the_snap_plays_keeps_mutes_and_undoes_with_pads_and_keys_only() {
    let mut r = Rig::empty();
    r.app.layout = snap::SNAP;
    let mut keys = crate::snap_input::Keys::default();
    let mut step = |r: &mut Rig, keys: &crate::snap_input::Keys, n: usize| {
        for _ in 0..n {
            crate::snap_input::SnapApp::snap_tick(&mut r.app, keys);
            r.app.poll_keep();
            r.audio();
        }
    };
    step(&mut r, &keys, 30);
    // hold lane 2, play two pads, then KEEP 1 (bottom-left)
    for pad in [8u8, 10] {
        keys = crate::snap_input::Keys::default().with(Key::Pad(1)).with(Key::Pad(pad));
        step(&mut r, &keys, 10);
        keys = crate::snap_input::Keys::default().with(Key::Pad(1));
        step(&mut r, &keys, 50);
    }
    assert_eq!(r.app.in_hands(), Some(1));
    step(&mut r, &crate::snap_input::Keys::default().with(Key::Pad(1)).with(Key::Pad(12)), 2);
    step(&mut r, &crate::snap_input::Keys::default(), 6);
    assert_eq!((r.lp(1).bars, r.lp(1).n), (1, 2), "{}", r.app.status);
    assert_eq!(r.app.running(), Some(true));
    assert!(r.peak > 0.02);
    assert_eq!(r.app.in_hands(), None, "no latch on the SNAP: the lane is let go with its pad");
    // one press each: F2 mutes the current lane, REC undoes, PLAY stops, F3 goes to the next lane
    let mut s = Script::new(&mut r.app);
    s.tap(Key::F(1));
    assert_eq!(s.presses, 1);
    assert!(s.app.sh.mute[1].load(Relaxed));
    s.tap(Key::Play);
    assert_eq!(s.app.running(), Some(false));
    s.tap(Key::F(2));
    assert_eq!(s.app.current, 2);
    s.tap(Key::Plus);
    let presses = s.presses;
    assert_eq!(presses, 4);
    drop(s);
    r.app.undo();
    step(&mut r, &crate::snap_input::Keys::default(), 3);
    assert!(r.lp(1).is_empty(), "REC (undo) took the keep back");
    // the play modes that need touch are not on the SNAP
    r.app.sh.t.set(lp(1, L_MODE), M_GLIDE);
    assert_eq!(r.app.mode(1), M_PADS);
    assert_eq!(modes::SNAP_MODES, [M_PADS]);
}

// ---------------------------------------------------------------------------------------------------------------
// the play modes
// ---------------------------------------------------------------------------------------------------------------

/// The surface point (x, y) in pixels of the surface, as a place on the picture.
fn at(x: f32, y: f32) -> (f32, f32) {
    (modes::AX as f32 + x, modes::AY as f32 + y)
}

fn in_mode(mode: i32) -> Rig {
    let mut r = Rig::empty();
    r.app.sh.t.set(lp(3, L_MODE), mode);
    r.idle(20);
    assert_eq!(r.peak, 0.0, "nothing sounds when a mode is chosen");
    r
}

#[test]
fn the_scroll_buttons_and_the_mode_chip_step_the_current_lanes_mode_and_each_lane_remembers_its_own() {
    let mut r = Rig::empty();
    assert_eq!(r.app.mode(3), M_PADS);
    let mut down = Input::default();
    down.navigation_steps = 1;
    r.frame(&down);
    assert_eq!(r.app.mode(3), M_GLIDE);
    assert_eq!(r.app.status, "LEAD MODE: GLIDE");
    // the MODE row: the right chevron steps forward, the left one back; each is a target of its own
    let (prev, next) = (((MODE_MID - 62) as f32, (MODE_Y + 24) as f32), ((MODE_MID + 62) as f32, (MODE_Y + 24) as f32));
    let hs = hits(false, 0, false);
    let of = |p: (f32, f32)| hs.iter().find(|h| h.contains(p.0, p.1)).map(|h| h.id);
    assert_eq!((of(prev), of(next)), (Some(HitId::ModePrev), Some(HitId::ModeNext)));
    for h in hs.iter().filter(|h| matches!(h.id, HitId::ModePrev | HitId::ModeNext)) {
        assert!(h.w >= 48.0 && h.h >= 48.0, "{:?} is {} x {}", h.id, h.w, h.h);
    }
    r.touch(next.0, next.1, 1);
    assert_eq!(r.app.mode(3), M_FLUX);
    r.touch(next.0, next.1, 1);
    assert_eq!(r.app.mode(3), M_STRUM);
    r.touch(prev.0, prev.1, 1);
    assert_eq!(r.app.mode(3), M_FLUX);
    assert_eq!(r.app.status, "LEAD MODE: FLUX");
    // the row's far ends belong to the same two targets, and back from the first mode wraps to the last
    r.touch((PX0 + 10) as f32, (MODE_Y + 10) as f32, 1);
    r.touch((PX0 + 10) as f32, (MODE_Y + 10) as f32, 1);
    assert_eq!(r.app.mode(3), M_PADS);
    r.touch((PX0 + 10) as f32, (MODE_Y + 10) as f32, 1);
    assert_eq!(r.app.mode(3), modes::MODE_NAMES.len() as i32 - 1);
    r.touch((PX0 + 4 * SEG - 10) as f32, (MODE_Y + 10) as f32, 1);
    assert_eq!(r.app.mode(3), M_PADS);
    r.app.sh.t.set(lp(3, L_MODE), M_FLUX);
    let mut up = Input::default();
    up.navigation_steps = -1;
    r.frame(&up);
    assert_eq!(r.app.mode(3), M_GLIDE);
    // another lane has its own
    r.frames(TAP_FRAMES as usize + 4, &pads(&[1]));
    assert_eq!(r.app.mode(1), M_PADS);
    r.frame(&down);
    assert_eq!((r.app.mode(1), r.app.mode(3)), (M_GLIDE, M_GLIDE));
    r.frame(&down);
    assert_eq!((r.app.mode(1), r.app.mode(3)), (M_FLUX, M_GLIDE));
    assert_eq!(r.app.view().mode, "FLUX");
    // the list has only finished modes, and the row wraps round them
    for _ in 0..modes::MODE_NAMES.len() {
        r.frame(&down);
    }
    assert_eq!(r.app.mode(1), M_FLUX);
}

/// The pixels of two pictures of the same size that differ, as (x, y).
fn differing(a: &[u8], b: &[u8], w: i32) -> Vec<(i32, i32)> {
    a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate().filter(|(_, (p, q))| p != q).map(|(i, _)| (i as i32 % w, i as i32 / w)).collect()
}

#[test]
fn a_long_instrument_name_stays_inside_its_ring_its_line_and_its_pad_on_both_screens() {
    use crate::ui_kit::{clip, elide, width, Face};
    let name = "Midnight Organ";
    assert_eq!(name.chars().count(), 14);
    let (modbus, mixer, bus, notes) = (Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), Arc::new(NoteBus::new()));
    notes.declare_instrument("midnight_organ", name).unwrap();
    let mut app = EncoreApp::new(modbus, mixer, bus, Some(notes), Arc::new(Clock::new()));
    app.sh.t.set(P_LANE, 3);
    app.tick(&Input::default());
    let short = app.paint();
    let short_menu = {
        app.menu = true;
        let p = app.paint();
        app.menu = false;
        p
    };
    assert!(app.routes[3].set_by_label(name), "the instrument is in the Plays list");
    assert_eq!(app.lane_name(3), "MIDNIGHT ORGAN");
    // what each place draws of it: whole letters that fit, and two dots where there is room to say it was cut
    let upper = app.lane_name(3);
    let rail = clip(&upper, Face::C14, 1.5, RAIL_NAME_W);
    let big = elide(&upper, Face::C24, 4.0, BIG_NAME_W);
    let snap_line = elide(&upper, Face::C24, 3.0, SNAP_NAME_W);
    assert!(width(&rail, Face::C14, 1.5) <= RAIL_NAME_W && !rail.is_empty() && upper.starts_with(&rail), "{rail}");
    assert!(width(&big, Face::C24, 4.0) <= BIG_NAME_W && big.ends_with("..") && big.len() > 6, "{big}");
    assert!(width(&snap_line, Face::C24, 3.0) <= SNAP_NAME_W && snap_line.ends_with(".."), "{snap_line}");
    assert_eq!(elide("LEAD", Face::C24, 4.0, BIG_NAME_W), "LEAD", "a name that fits is left alone");
    // the Rove's main screen: nothing changes outside lane 4's ring and the big ring's name
    let long = app.paint();
    let cy = RING_Y0 + 3 * RING_STEP;
    let d = differing(&short, &long, W);
    assert!(!d.is_empty());
    for (x, y) in d {
        let in_rail = (x - RING_X).abs() <= RAIL_NAME_W / 2 + 1 && (y - cy).abs() <= 10;
        let in_big = (x as f32 - BIG_X).abs() <= BIG_NAME_W as f32 / 2.0 + 2.0 && (y as f32 - BIG_Y - 4.0).abs() <= 34.0;
        assert!(in_rail || in_big, "the long name reaches {x},{y}");
    }
    // the settings sheet: only the title and the rows that name the lane or what it plays
    app.menu = true;
    let long_menu = app.paint();
    app.menu = false;
    for (x, y) in differing(&short_menu, &long_menu, W) {
        let title = y < 50;
        let (r0, r1) = (row_rect(0), row_rect(1));
        let rows = [r0, r1].iter().any(|r| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3);
        assert!(title || rows, "the long name reaches {x},{y} of the sheet");
    }
    // the SNAP: lane 4's ring and the name's line (RINGS); lane 4's pad (PADS)
    app.layout = snap::SNAP;
    for (view, boxes) in [(0usize, vec![(280 - 22, 112 - 10, 44, 20), (8, 158, 304, 26)]), (1, vec![(7 + 3 * 78, 24, 72, 39)])] {
        app.snap.view = view;
        app.routes[3].reset();
        let a = app.paint();
        assert!(app.routes[3].set_by_label(name));
        let b = app.paint();
        assert_eq!(a.len(), (snap::SNAP_W * snap::SNAP_H * 4) as usize);
        let d = differing(&a, &b, snap::SNAP_W);
        assert!(!d.is_empty(), "SNAP view {view} shows the name");
        for (x, y) in d {
            // (the row line at the bottom shows Plays when that is the row in focus)
            let row_line = y >= 196 && y < 218;
            assert!(row_line || boxes.iter().any(|r| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3), "SNAP view {view}: the long name reaches {x},{y}");
        }
    }
}

/// Plays `n` short notes on the current lane from a MIDI keyboard, one every `every` frames, each a different pitch
/// or time so none is merged by the catch.
fn play_many(r: &mut Rig, n: usize, every: usize) {
    for k in 0..n {
        let mut i = Input::default();
        i.midi_keys.0[48 + k % 24] = 90;
        r.frames(every - 1, &i);
        r.idle(1);
    }
}

#[test]
fn a_keep_that_drops_notes_says_catch_full_until_that_loop_is_replaced() {
    // more than a loop holds: 150 notes in under four bars (a bar is 120 frames)
    let mut r = Rig::empty();
    r.app.sh.t.set(P_PULL, 0);
    r.idle(10);
    play_many(&mut r, 150, 3);
    r.to_bar_plus(8);
    assert!(!r.app.view().full);
    let clean = r.app.paint();
    r.app.keep(4);
    r.idle(4);
    assert!(r.app.status.starts_with("KEPT 4 BARS ON LEAD: 128 NOTES"), "{}", r.app.status);
    assert_eq!(r.lp(3).n as usize, MAXN);
    assert_eq!(r.app.sh.out.full.load(Relaxed), 1);
    assert!(r.app.view().full && r.app.catch_full(3) && !r.app.catch_full(2));
    // the words are on the picture, dim, in the top bar, also once the KEPT line has gone
    use crate::ui_kit::{width, Face};
    let w = width(FULL_WORDS, Face::R14, 2.0);
    let words_lit = |px: &[u8]| (16..34).flat_map(|y| (640 - w..640).map(move |x| (x, y))).filter(|(x, y)| px[((y * W + x) * 4) as usize] > 50).count();
    assert_eq!(words_lit(&clean), 0);
    let px = r.app.paint();
    assert!(words_lit(&px) > 60, "CATCH FULL is drawn ({} lit pixels)", words_lit(&px));
    let brightest = (16..34).flat_map(|y| (640 - w..640).map(move |x| (x, y))).map(|(x, y)| px[((y * W + x) * 4) as usize]).max().unwrap();
    assert!(brightest <= (DIM >> 16) as u8 + 2, "the words are dim ({brightest})");
    r.idle(STATUS_FRAMES as usize + 5);
    assert!(r.app.status.is_empty() && words_lit(&r.app.paint()) > 60);
    // another lane does not show it; the SNAP says FULL on the lane's line
    r.app.sh.mute[3].store(true, Relaxed);
    r.idle(90);
    r.app.current = 2;
    assert!(!r.app.view().full && words_lit(&r.app.paint()) == 0);
    r.app.current = 3;
    r.app.sh.mute[3].store(false, Relaxed);
    r.app.layout = snap::SNAP;
    let with = r.app.paint();
    r.app.full_mark[3] = None;
    let without = r.app.paint();
    assert!(differing(&with, &without, snap::SNAP_W).iter().all(|(_, y)| (164..182).contains(y)) && with != without, "the SNAP's line says FULL");
    r.app.layout = snap::ROVE;
    r.app.full_mark[3] = Some(r.app.sh.loops[3].rev.load(Relaxed));
    assert!(r.app.view().full);
    // UNDO takes the short loop away, and the words with it; a keep that fits does not say it
    r.app.undo();
    r.idle(3);
    assert!(!r.app.view().full);
    r.idle(600);
    play_many(&mut r, 6, 12);
    r.to_bar_plus(8);
    r.app.keep(1);
    r.idle(4);
    assert!(r.app.status.starts_with("KEPT 1 BAR ON LEAD"), "{}", r.app.status);
    assert!(!r.app.view().full && r.app.sh.out.full.load(Relaxed) == 1);

    // more than the history remembers: 300 notes in eight bars, of which the ring of 256 has lost the first
    let mut r = Rig::empty();
    r.app.sh.t.set(P_PULL, 0);
    r.idle(10);
    play_many(&mut r, 300, 3);
    r.to_bar_plus(8);
    r.app.keep(8);
    r.idle(4);
    assert!(r.app.status.starts_with("KEPT 8 BARS ON LEAD"), "{}", r.app.status);
    assert!(r.app.view().full, "the history had lost notes inside the eight bars");
    // a keep of the last bar alone lost nothing
    r.app.keep(1);
    r.idle(4);
    assert!(r.app.status.starts_with("KEPT 1 BAR ON LEAD"), "{}", r.app.status);
    assert!(!r.app.view().full);
}

#[test]
fn glide_sings_notes_of_the_key_across_two_octaves_and_keep_keeps_them() {
    let mut r = in_mode(M_GLIDE);
    let cx = r.app.ctx(3);
    let cols = modes::glide::columns(&cx);
    assert_eq!(cols, 15, "two octaves of a seven-note scale and the tonic above");
    let (root, scale) = (r.app.sh.get(P_ROOT), r.app.sh.get(P_SCALE) as usize);
    let cw = modes::AW as f32 / cols as f32;
    // every column is a note of the key, rising, two octaves from the first to the last
    let notes: Vec<i32> = (0..cols).map(|c| modes::glide::note_at(&cx, (c as f32 + 0.5) * cw) as i32).collect();
    assert!(notes.iter().all(|n| in_scale(*n, root, scale)) && notes.windows(2).all(|w| w[1] > w[0]));
    assert_eq!(notes[14] - notes[0], 24);
    // touch the third column near the top: that note sounds on the lane, the lane is taken, the left hand is high
    r.to_bar_plus(0);
    let (x, y) = at(2.5 * cw, 40.0);
    r.app.pointer(x, y);
    r.idle(20);
    assert_eq!(r.held(3), vec![notes[2] as u8]);
    assert_eq!(r.app.in_hands(), Some(3), "a touch on the surface takes the lane");
    assert!(r.app.sh.out.ctl[3][0].get() > 0.85, "up is the left-hand control: {}", r.app.sh.out.ctl[3][0].get());
    assert!(r.peak > 0.02, "heard");
    // drag to the sixth column, lower: the new note goes down before the old one comes up (legato), then one note
    let (x, y) = at(5.5 * cw, 200.0);
    r.app.pointer(x, y);
    r.app.tick(&Input::default());
    assert_eq!(r.held(3), vec![notes[2] as u8, notes[5] as u8], "one frame of overlap");
    r.audio();
    r.idle(20);
    assert_eq!(r.held(3), vec![notes[5] as u8]);
    assert!(r.app.sh.out.ctl[3][0].get() < 0.35);
    assert!(r.app.sh.glide[3].get() > 0.1, "the lane's own voice slides ({} s)", r.app.sh.glide[3].get());
    r.app.pointer(-1.0, -1.0);
    r.idle(3);
    assert!(r.held(3).is_empty(), "lifted: silence follows");
    // KEEP keeps the notes and the movement
    r.to_bar_plus(8);
    r.frames(2, &pads(&[12]));
    r.idle(4);
    let lp = r.lp(3);
    assert!(lp.bars == 1 && lp.n == 2 && lp.has_ctl(0), "kept {} notes: {}", lp.n, r.app.status);
    assert_eq!(lp.notes().iter().map(|n| n.note as i32).collect::<Vec<_>>(), vec![notes[2], notes[5]]);
    // a HITS lane has the eight hits across the width
    r.app.sh.t.set(model::lp(3, L_PADS), 1);
    let cx = r.app.ctx(3);
    assert_eq!(modes::glide::columns(&cx), 8);
    assert_eq!(modes::glide::note_at(&cx, modes::AW as f32 - 1.0), HIT_NOTES[7]);
}

#[test]
fn glide_slides_the_lanes_own_voice_instead_of_starting_a_new_note() {
    use super::voices::Poly;
    let pitch = |legato: f32| {
        let mut p = Poly::new(SR);
        p.timbre = 2;
        p.legato = legato;
        p.note_on(60, 100);
        let mut buf = vec![0.0f32; 9600];
        p.render(&mut buf);
        p.note_on(72, 100);
        p.note_off(60);
        let sounding = p.sounding();
        let mut buf = vec![0.0f32; 2400];
        p.render(&mut buf);
        // zero crossings in the 50 ms after the second note: about 13 at 262 Hz, 26 at 523 Hz
        (buf.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count(), sounding)
    };
    let (jump, voices) = pitch(0.0);
    let (slide, one) = pitch(0.3);
    assert_eq!(one, 1, "legato: the same voice goes on");
    assert!(voices >= 1);
    assert!(slide < jump, "with a 300 ms slide the pitch has not arrived after 50 ms ({slide} crossings against {jump})");
    assert!(slide > 11, "and it is on its way up from the first note ({slide})");
}

#[test]
fn flux_puts_an_effect_on_the_held_lane_or_on_the_band_and_keep_keeps_the_movement() {
    let mut r = in_mode(M_FLUX);
    // no lane in your hands: the touch is on the band's output, and letting go takes it out
    let (x, y) = at(100.0, 150.0);
    r.app.pointer(x, y);
    r.idle(3);
    assert!(r.app.sh.band_flux.load(Relaxed), "on the band");
    let (fx, fy) = modes::flux::xy_at(100.0, 150.0);
    assert!((r.app.sh.band_xy[0].get() - fx).abs() < 1e-4 && (r.app.sh.band_xy[1].get() - fy).abs() < 1e-4);
    assert_eq!(r.app.sh.out.ctl[3][0].get(), -1.0, "no lane's controls move");
    r.app.pointer(-1.0, -1.0);
    r.idle(2);
    assert!(!r.app.sh.band_flux.load(Relaxed));
    // the PAIR chip steps the pair, the HOLD chip keeps the effect in after the finger leaves
    assert_eq!(r.app.sh.get(P_FLUX), 0);
    let (cx, cy) = at(20.0, 20.0);
    r.touch(cx, cy, 1);
    assert_eq!(r.app.sh.get(P_FLUX), 1);
    let (hx, hy) = at(modes::AW as f32 - 50.0, 20.0);
    r.touch(hx, hy, 1);
    r.touch(x, y, 2);
    assert!(r.app.sh.band_flux.load(Relaxed), "held in");
    r.touch(hx, hy, 1);
    assert!(!r.app.sh.band_flux.load(Relaxed), "HOLD off: out");
    // with the lane held (its pad), X and Y are the lane's two controls
    r.to_bar_plus(0);
    r.app.pointer(x, y);
    for k in 0..124 {
        let (mx, my) = at(100.0 + k as f32, 150.0);
        r.app.pointer(mx, my);
        r.frame(&pads(&[3]));
    }
    assert!(!r.app.sh.band_flux.load(Relaxed), "a held lane takes the effect from the band");
    let (lx, ly) = (r.app.sh.out.ctl[3][0].get(), r.app.sh.out.ctl[3][1].get());
    assert!((lx - modes::flux::xy_at(223.0, 150.0).0).abs() < 0.01 && (ly - fy).abs() < 0.01, "x {lx} y {ly}");
    r.app.pointer(-1.0, -1.0);
    r.frames(2, &pads(&[3, 12]));
    r.idle(4);
    let lp = r.lp(3);
    assert!(lp.bars == 1 && lp.has_ctl(0) && lp.has_ctl(1), "the movement is kept: {}", r.app.status);
    // and it plays the effect again with nothing touched
    r.idle(40);
    assert!(r.app.sh.out.ctl[3][0].get() > 0.2 && (r.app.sh.out.ctl[3][1].get() - fy).abs() < 0.02);
}

#[test]
fn flux_on_a_lane_changes_that_lanes_sound_and_only_while_it_is_in() {
    use super::engine_tests::{Bench, BLOCK};
    let run = |touch: bool| {
        let mut b = Bench::new();
        b.sh.t.set(lp(1, L_MODE), M_FLUX);
        b.sh.t.set(P_FLUX, 0);
        b.sh.t.set(lp(1, L_TONE), 100);
        let tone: Vec<f32> = (0..BLOCK).map(|i| (i as f32 * 0.9).sin() * 0.3).collect();
        for k in 0..400 {
            if touch && k == 100 {
                b.sh.hand_lane.store(1, Relaxed);
                b.sh.hand_on[0].store(true, Relaxed);
                b.sh.hand_on[1].store(true, Relaxed);
                b.sh.hand[0].set(0.1);
                b.sh.hand[1].set(0.2);
            }
            if k == 250 {
                b.sh.hand_lane.store(-1, Relaxed);
            }
            b.block_with([&[], &tone, &[], &[]]);
        }
        (b.rms(10_000, 18_000), b.rms(30_000, 48_000), b.rms(70_000, 78_000))
    };
    let (a0, a1, a2) = run(false);
    let (b0, b1, b2) = run(true);
    assert!((a0 - b0).abs() < 1e-6 && (a2 - b2).abs() < a2 * 0.02, "before and after the touch the lane is as it was");
    assert!((a0 - a1).abs() < a0 * 0.02);
    assert!(b1 < a1 * 0.3, "a 6.9 kHz tone through the filter at 135 Hz is far quieter ({b1} against {a1})");
}

#[test]
fn strum_plays_the_chord_the_pads_pick_and_a_faster_swipe_is_louder() {
    let mut r = in_mode(M_STRUM);
    let (root, scale) = (r.app.sh.get(P_ROOT), r.app.sh.get(P_SCALE) as usize);
    // the six strings of every chord are notes of the key, rising
    for chord in 0..8 {
        let cx = r.app.ctx(3);
        let notes: Vec<i32> = (0..modes::strum::STRINGS).map(|i| modes::strum::string_note(&cx, chord, i) as i32).collect();
        assert!(notes.iter().all(|n| in_scale(*n, root, scale)) && notes.windows(2).all(|w| w[1] > w[0]), "chord {chord}: {notes:?}");
    }
    let cx = r.app.ctx(3);
    assert_eq!(modes::strum::string_note(&cx, 7, 0) - modes::strum::string_note(&cx, 0, 0), 12);
    // a single touch plucks the nearest string
    r.to_bar_plus(0);
    let (x, y) = at(200.0, modes::strum::string_y(2) + 5.0);
    r.app.pointer(x, y);
    r.idle(3);
    assert_eq!(r.held(3), vec![modes::strum::string_note(&cx, 0, 2)]);
    assert!(r.app.in_hands() == Some(3) && r.peak > 0.02);
    r.app.pointer(-1.0, -1.0);
    r.idle(modes::strum::RING as usize + 2);
    assert!(r.held(3).is_empty(), "a string rings for a while and then lets go");
    // the play pads pick the chord (they play no notes of their own): pad 5 from the lowest is the chord on the fifth step
    r.frames(2, &pads(&[4]));
    r.idle(2);
    assert_eq!(r.app.surfaces[3].strum.chord, 4);
    assert!(r.held(3).is_empty());
    // a swipe down across all six strums them all
    let cx = r.app.ctx(3);
    let swipe = |r: &mut Rig, frames: usize| {
        let (x, y0) = at(200.0, 30.0);
        r.app.pointer(x, y0);
        for k in 1..=frames {
            r.app.pointer(x, y0 + 230.0 * k as f32 / frames as f32);
            r.idle(1);
        }
        r.app.pointer(-1.0, -1.0);
        let vel: Vec<u8> = (0..128).map(|n| r.app.sh.keys[3][n].load(Relaxed)).filter(|v| *v > 0).collect();
        let held = r.held(3);
        r.idle(modes::strum::RING as usize + 3);
        (held, vel)
    };
    let (held, slow) = swipe(&mut r, 24);
    let want: Vec<u8> = (0..modes::strum::STRINGS).map(|i| modes::strum::string_note(&cx, 4, i)).collect();
    assert_eq!(held, want, "all six strings of chord V");
    let (_, fast) = swipe(&mut r, 4);
    assert!(fast.iter().map(|v| *v as u32).sum::<u32>() > 0 && fast.iter().map(|v| *v as u32).sum::<u32>() > slow.iter().map(|v| *v as u32).sum::<u32>() + 60, "fast {fast:?} slow {slow:?}");
    // KEEP keeps the strums
    r.to_bar_plus(0);
    let _ = swipe(&mut r, 6);
    r.to_bar_plus(0);
    r.idle(4);
    r.frames(2, &pads(&[12]));
    r.idle(4);
    let lp = r.lp(3);
    assert!(lp.bars == 1 && lp.n == 6, "kept {} notes: {}", lp.n, r.app.status);
    assert!(lp.notes().iter().all(|n| in_scale(n.note as i32, root, scale)));
}

#[test]
fn every_modes_surface_lets_go_of_everything_when_the_app_is_left() {
    for mode in 1..modes::MODE_NAMES.len() as i32 {
        let mut r = in_mode(mode);
        let (x, y) = at(200.0, modes::strum::string_y(1));
        r.app.pointer(x, y);
        r.idle(3);
        r.app.on_exit();
        r.idle(3);
        assert!((0..LANES).all(|l| r.held(l).is_empty()), "mode {mode}: no note left held");
        assert_eq!(r.app.sh.hand_lane.load(Relaxed), -1);
        assert!(!r.app.sh.band_flux.load(Relaxed));
        // the trait object of every mode answers
        let cx = r.app.ctx(3);
        let s: &mut dyn Surface = r.app.surfaces[3].get(mode);
        s.touch(Touch::Up, &cx);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// CHOP, ORBIT, DRAW, AIR, WHEEL, REEL
// ---------------------------------------------------------------------------------------------------------------

use super::modes::{Head, H_FREE, H_REPEAT, H_REVERSE, H_SCRUB, H_STOP, M_AIR, M_CHOP, M_DRAW, M_ORBIT, M_REEL, M_WHEEL};

/// A one-bar loop of four notes of A minor, one on each beat: A4, B4, C5, D5.
fn four_beats() -> Loop {
    let mut lp = Loop::EMPTY;
    lp.bars = 1;
    for (k, note) in [69u8, 71, 72, 74].into_iter().enumerate() {
        lp.push(Note { at: (k as i64 * TPB) as u16, len: 20, note, vel: 100 });
    }
    lp
}

/// What the history remembers of `lane`, in time order: (tick, note, length if it has ended).
fn remembered(r: &Rig, lane: u8) -> Vec<(i64, u8, Option<i64>)> {
    let mut v: Vec<(i64, u8, Option<i64>)> = (0..HN).filter_map(|s| r.app.sh.hist.get(s)).filter(|h| h.lane == lane).map(|h| (h.on, h.note, h.len)).collect();
    v.sort();
    v
}

/// The lead lane in `mode` with `four_beats` as its loop, the band playing, just past a bar line.
fn with_loop(mode: i32) -> Rig {
    let mut r = Rig::empty();
    r.app.sh.put_loop(3, &four_beats());
    r.app.sh.t.set(lp(3, L_MODE), mode);
    r.idle(20);
    assert_eq!(r.peak, 0.0, "nothing sounds when a mode is chosen, loop or not");
    r.app.toggle_play();
    r.idle(4);
    r.to_bar_plus(4);
    r
}

fn head_kind(r: &Rig, lane: usize) -> u8 {
    Head::unpack(r.app.sh.head[lane].load(Relaxed)).0
}

/// Every note the lead lane's surface (or anything else) holds, frame by frame, as the notes that went down.
fn note_ons(r: &mut Rig, frames: usize, input: &Input) -> Vec<(usize, u8, u8)> {
    let mut out = Vec::new();
    let mut prev = [0u8; 128];
    for f in 0..frames {
        r.frame(input);
        for n in 0..128 {
            let v = r.app.sh.keys[3][n].load(Relaxed);
            if v > 0 && prev[n] == 0 {
                out.push((f, n as u8, v));
            }
            prev[n] = v;
        }
    }
    out
}

fn in_key(r: &Rig, note: u8) -> bool {
    in_scale(note as i32, r.app.sh.get(P_ROOT), r.app.sh.get(P_SCALE) as usize)
}

#[test]
fn the_new_modes_surface_controls_are_48_px_or_more_and_apart() {
    use modes::{chop, draw, orbit, wheel, AH, AW};
    let mut rects: Vec<(i32, i32, i32, i32)> = (0..chop::SLICES).map(chop::slice_rect).collect();
    rects.extend((0..4).map(|k| (chop::REP.0 + k * chop::REP.2 / 4, chop::REP.1, chop::REP.2 / 4, chop::REP.3)));
    let apart = |rects: &[(i32, i32, i32, i32)], what: &str| {
        for (i, a) in rects.iter().enumerate() {
            assert!(a.2 >= 48 && a.3 >= 48, "{what}: {a:?} is smaller than 48 px");
            assert!(a.0 >= 0 && a.1 >= 0 && a.0 + a.2 <= AW && a.1 + a.3 <= AH, "{what}: {a:?} leaves the surface");
            for b in rects.iter().skip(i + 1) {
                assert!(a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1, "{what}: {a:?} and {b:?} overlap");
            }
        }
    };
    apart(&rects, "CHOP");
    apart(&[orbit::CLEAR, orbit::GRAV, (orbit::FX as i32, orbit::FY as i32, orbit::FW as i32, orbit::FH as i32)], "ORBIT");
    apart(&[draw::CLEAR, draw::FIELD], "DRAW");
    // WHEEL: the hub is a disc 72 px across; a chord's wedge is at least 48 px wide where its name is and 116 long
    assert!(wheel::HUB_R * 2.0 >= 48.0);
    assert!(std::f32::consts::TAU * 100.0 / 8.0 >= 48.0 && wheel::RIM_R - wheel::HUB_R >= 48.0);
    assert!(wheel::BANDS[0] - wheel::HUB_R >= 34.0 && wheel::RIM_R - wheel::BANDS[1] >= 34.0);
    // all eleven modes are in the list, each lane can be in any of them, and the SNAP offers PADS alone
    assert_eq!(modes::MODE_NAMES, ["PADS", "GLIDE", "FLUX", "STRUM", "CHOP", "ORBIT", "DRAW", "AIR", "WHEEL", "REEL", "PLANETS"]);
    assert_eq!(DEFS[lp(0, L_MODE)].max, 10);
    let mut r = Rig::empty();
    r.app.sh.t.set(lp(3, L_MODE), M_REEL);
    r.app.layout = snap::SNAP;
    assert_eq!(r.app.mode(3), M_PADS);
}

#[test]
fn chop_says_so_when_the_lane_has_no_loop() {
    let mut r = in_mode(M_CHOP);
    r.app.toggle_play();
    let (x, y) = at(100.0, 100.0);
    r.app.pointer(x, y);
    r.idle(20);
    assert_eq!(head_kind(&r, 3), H_FREE, "there is nothing to chop");
    assert_eq!(r.app.surfaces[3].chop.held, None);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.peak, 0.0);
    // the picture says it in words where the slices would be
    let empty = r.app.paint();
    r.app.sh.put_loop(3, &four_beats());
    r.idle(2);
    let full = r.app.paint();
    assert!(differing(&empty, &full, W).len() > 2000, "the slices appear with a loop");
}

#[test]
fn chop_jumps_to_the_slice_touched_repeats_it_while_held_and_is_back_in_time_on_release() {
    use modes::chop::{repeat_of, slice_rect, REP};
    let mut r = with_loop(M_CHOP);
    // free: the loop's own notes, each on its beat (and remembered, because the lane is in CHOP)
    r.idle(130);
    let free = remembered(&r, 3);
    assert!(free.len() >= 4);
    for (on, note, _) in &free {
        let beat = on.rem_euclid(BAR_TICKS) / TPB;
        assert_eq!((on.rem_euclid(TPB), *note), (0, [69u8, 71, 72, 74][beat as usize]), "the loop plays in time");
    }
    // hold slice 9 (the third beat, C5): it is struck every slice length (24 ticks) while the finger is down
    r.to_bar_plus(4);
    let from = r.eng.now();
    let (sx, sy, sw, sh) = slice_rect(8);
    let (x, y) = at((sx + sw / 2) as f32, (sy + sh / 2) as f32);
    r.app.pointer(x, y);
    r.idle(60);
    assert_eq!(r.app.surfaces[3].chop.held, Some(8));
    assert_eq!(Head::unpack(r.app.sh.head[3].load(Relaxed)), (H_REPEAT, Head::unpack(r.app.sh.head[3].load(Relaxed)).1, 192, 24));
    assert_eq!(repeat_of(1, 8, 0), (192, 24));
    let to = r.eng.now();
    let chopped: Vec<(i64, u8)> = remembered(&r, 3).into_iter().filter(|h| h.0 > from && h.0 <= to).map(|h| (h.0, h.1)).collect();
    assert!(chopped.len() >= 6, "the slice repeats ({} times)", chopped.len());
    assert!(chopped.iter().all(|c| c.1 == 72), "only the slice's note: {chopped:?}");
    assert!(chopped.windows(2).all(|w| w[1].0 - w[0].0 == 24), "every 24 ticks: {chopped:?}");
    assert!((r.app.sh.out.pos[3].get() - 0.5).abs() < 0.07, "the playhead is in the slice ({})", r.app.sh.out.pos[3].get());
    // let go: the loop is where it would have been, so every note after it is on its own beat again
    r.app.pointer(-1.0, -1.0);
    r.idle(2);
    assert_eq!(head_kind(&r, 3), H_FREE);
    let back = r.eng.now();
    r.idle(140);
    let after: Vec<(i64, u8)> = remembered(&r, 3).into_iter().filter(|h| h.0 > back + 2).map(|h| (h.0, h.1)).collect();
    assert!(after.len() >= 4);
    for (on, note) in &after {
        assert_eq!((on.rem_euclid(TPB), *note), (0, [69u8, 71, 72, 74][(on.rem_euclid(BAR_TICKS) / TPB) as usize]), "back in time: {after:?}");
    }
    // REPEAT: a touch on the row, or the stick; a quarter of the slice is 6 ticks
    let (x, y) = at((REP.0 + REP.2 * 5 / 8) as f32, (REP.1 + 20) as f32);
    r.touch(x, y, 1);
    assert_eq!(r.app.sh.get(P_CHOP), 2);
    let mut stick = Input::default();
    stick.stick = [1.0, 0.0];
    r.frames(5, &stick);
    assert_eq!(r.app.sh.get(P_CHOP), 3, "one step for one push of the stick");
    assert_eq!(r.app.sh.bend.get(), 0.0, "the stick does not bend the pitch in CHOP");
    stick.stick = [-1.0, 0.0];
    r.idle(2);
    r.frames(3, &stick);
    r.idle(2);
    assert_eq!(r.app.sh.get(P_CHOP), 2);
    r.to_bar_plus(30);
    let from = r.eng.now();
    let (sx, sy, _, _) = slice_rect(0);
    let (x, y) = at((sx + 30) as f32, (sy + 30) as f32);
    r.app.pointer(x, y);
    r.idle(20);
    r.app.pointer(-1.0, -1.0);
    let quick: Vec<i64> = remembered(&r, 3).into_iter().filter(|h| h.0 > from && h.1 == 69).map(|h| h.0).collect();
    assert!(quick.len() >= 6 && quick.windows(2).take(5).all(|w| w[1] - w[0] == 6), "a quarter of the slice: {quick:?}");
}

#[test]
fn chop_is_kept_as_the_lanes_loop_chops_and_all() {
    use modes::chop::slice_rect;
    let mut r = with_loop(M_CHOP);
    r.app.sh.t.set(P_PULL, 0);
    r.to_bar_plus(360);
    // from just before a bar line, most of the bar with the second beat's slice held, then the bar's end as it is
    let (sx, sy, _, _) = slice_rect(4);
    let (x, y) = at((sx + 30) as f32, (sy + 30) as f32);
    r.app.pointer(x, y);
    r.idle(85);
    r.app.pointer(-1.0, -1.0);
    r.to_bar_plus(8);
    r.app.keep(1);
    r.idle(4);
    assert!(r.app.status.starts_with("KEPT 1 BAR ON LEAD"), "{}", r.app.status);
    let kept = r.lp(3);
    let b: Vec<u8> = kept.notes().iter().map(|n| n.note).collect();
    assert!(b.iter().filter(|n| **n == 71).count() >= 8, "the repeats are in the loop: {b:?}");
    assert!(b.contains(&74), "and so is what the loop played after the finger lifted: {b:?}");
    assert!(!b.contains(&69), "the first beat was chopped over: {b:?}");
    // LAYER does not lay the old loop under a chopped take (the take is the loop already)
    r.app.sh.t.set(P_MODE, 1);
    r.idle(125);
    r.to_bar_plus(8);
    r.app.keep(1);
    r.idle(4);
    assert_eq!(r.lp(3).n, kept.n, "{:?}", r.lp(3).notes().iter().map(|n| (n.at, n.note)).collect::<Vec<_>>());
}

/// A flick on the ORBIT field: the finger goes down at (x, y) of the field and moves (dx, dy) a frame for 6 frames.
fn flick(r: &mut Rig, x: f32, y: f32, dx: f32, dy: f32) {
    use modes::orbit::FY;
    for k in 0..6 {
        let (px, py) = at(x + dx * k as f32, FY + y + dy * k as f32);
        r.app.pointer(px, py);
        r.idle(1);
    }
    r.app.pointer(-1.0, -1.0);
}

#[test]
fn orbit_balls_bounce_and_play_notes_of_the_key_where_they_hit_as_loud_as_they_hit() {
    use modes::orbit::{note_at_field, BALLS, CLEAR, FW, GRAV};
    let run = || {
        let mut r = in_mode(M_ORBIT);
        flick(&mut r, 60.0, 100.0, 7.0, 3.0);
        assert_eq!(r.app.surfaces[3].orbit.count(), 1);
        assert!(r.app.latched, "a touch on the surface takes the lane");
        let ons = note_ons(&mut r, 400, &Input::default());
        (r, ons)
    };
    let (mut r, ons) = run();
    assert!(ons.len() >= 8, "the ball keeps bouncing: {} notes", ons.len());
    assert!(ons.iter().all(|o| in_key(&r, o.1)), "every bounce is a note of the key: {ons:?}");
    assert!(r.peak > 0.02, "and is heard");
    assert!(ons.iter().map(|o| o.1).collect::<std::collections::BTreeSet<_>>().len() >= 3, "different places, different notes");
    // the same flick gives the same notes on the same frames
    let (_, again) = run();
    assert_eq!(ons, again, "the physics is deterministic");
    // where across the field is the pitch: a ball going straight up and down plays one note, low at the left, high at the right
    let cx = r.app.ctx(3);
    for (x, want) in [(10.0, note_at_field(&cx, 10.0)), (FW - 10.0, note_at_field(&cx, FW - 10.0))] {
        r.app.surfaces[3].orbit.clear();
        r.app.surfaces[3].orbit.throw(x, 100.0, 0.0, 6.0);
        let ons = note_ons(&mut r, 200, &Input::default());
        assert!(ons.len() >= 3 && ons.iter().all(|o| o.1 == want), "x {x}: {ons:?}, want {want}");
    }
    assert!(note_at_field(&cx, 10.0) < note_at_field(&cx, FW - 10.0));
    // how fast is how loud
    let mut loud = [0u8; 2];
    for (k, v) in [2.0f32, 12.0].into_iter().enumerate() {
        r.app.surfaces[3].orbit.clear();
        r.idle(10);
        r.app.surfaces[3].orbit.throw(100.0, 100.0, 0.0, v);
        loud[k] = note_ons(&mut r, 200, &Input::default())[0].2;
    }
    assert!(loud[1] > loud[0] + 30, "slow {} fast {}", loud[0], loud[1]);
    // never more than eight balls
    for k in 0..12 {
        flick(&mut r, 40.0 + 15.0 * k as f32, 80.0, 3.0, 2.0);
    }
    assert_eq!(r.app.surfaces[3].orbit.count(), BALLS);
    // they go on while another lane is played, and stop with CLEAR
    r.app.current = 1;
    r.app.latched = false;
    assert!(!note_ons(&mut r, 120, &Input::default()).is_empty(), "the balls play while lane 2 is current");
    r.app.current = 3;
    let (x, y) = at((CLEAR.0 + 50) as f32, (CLEAR.1 + 24) as f32);
    r.touch(x, y, 1);
    assert_eq!(r.app.surfaces[3].orbit.count(), 0);
    r.idle(12);
    assert!(r.held(3).is_empty(), "CLEAR: silence");
    assert!(note_ons(&mut r, 100, &Input::default()).is_empty());
    // GRAVITY: the strip sets the row; the left hand over its sensor is gravity too, and does not move TONE
    let (x, y) = at((GRAV.0 + 24) as f32, (GRAV.1 + GRAV.3 - 9) as f32);
    r.touch(x, y, 1);
    assert_eq!(r.app.sh.get(P_GRAV), 100);
    r.app.sh.t.set(P_GRAV, 0);
    r.app.surfaces[3].orbit.throw(100.0, 40.0, 3.0, 0.0);
    r.idle(30);
    assert_eq!(r.app.surfaces[3].orbit.balls[0].vy, 0.0, "no gravity: it flies level");
    let mut hand = Input::default();
    hand.hands = [0.8, 0.0];
    r.app.latched = true;
    r.frames(30, &hand);
    assert!(r.app.surfaces[3].orbit.balls[0].vy != 0.0 && (r.app.surfaces[3].orbit.gravity - 0.8).abs() < 1e-3, "the left hand pulls it down");
    assert_eq!(r.app.sh.out.ctl[3][0].get(), -1.0, "the hand is the gravity, not the lane's TONE");
    // with gravity every ball comes to rest and is taken away
    r.frames(2400, &hand);
    assert_eq!(r.app.surfaces[3].orbit.count(), 0, "the balls come to rest");
}

#[test]
fn orbit_is_kept_like_played_notes() {
    let mut r = in_mode(M_ORBIT);
    flick(&mut r, 60.0, 100.0, 8.0, 5.0);
    r.idle(150);
    r.to_bar_plus(8);
    r.app.keep(1);
    r.idle(4);
    assert!(r.app.status.starts_with("KEPT 1 BAR ON LEAD"), "{}", r.app.status);
    let kept = r.lp(3);
    assert!(kept.n >= 2 && kept.notes().iter().all(|n| in_key(&r, n.note)), "{:?}", kept.notes());
}

/// Draws a straight line on the DRAW field from (u0, v0) to (u1, v1), each 0..1 (v: 1 at the top), then lifts.
fn draw_line(r: &mut Rig, u0: f32, v0: f32, u1: f32, v1: f32) {
    use modes::draw::FIELD;
    for k in 0..=24 {
        let t = k as f32 / 24.0;
        let (u, v) = (u0 + (u1 - u0) * t, v0 + (v1 - v0) * t);
        let (x, y) = at(FIELD.0 as f32 + u * (FIELD.2 - 1) as f32, FIELD.1 as f32 + (1.0 - v) * (FIELD.3 - 1) as f32);
        r.app.pointer(x, y);
        r.idle(1);
    }
    r.app.pointer(-1.0, -1.0);
    r.idle(1);
}

#[test]
fn draw_turns_a_line_into_the_next_bars_melody_in_key_and_on_the_grid_and_replays_it() {
    use modes::draw::CLEAR;
    let mut r = in_mode(M_DRAW);
    r.to_bar_plus(8);
    // a line from the bottom left to the top right: nothing sounds until the next bar line
    draw_line(&mut r, 0.01, 0.02, 0.99, 0.98);
    assert!(r.app.surfaces[3].draw.pending && r.held(3).is_empty());
    assert_eq!(r.peak, 0.0, "drawing makes no sound");
    let cx = r.app.ctx(3);
    r.to_bar_plus(0);
    r.idle(1);
    assert!(!r.app.surfaces[3].draw.pending, "the bar line took the line");
    let melody = r.app.surfaces[3].draw.melody(&cx);
    // sixteen steps (the 1/16 grid), fifteen rows: a rising line is a rising run of notes of the key, no step empty
    assert!(melody.len() >= 12 && melody.iter().map(|m| m.1).sum::<usize>() == 16, "{melody:?}");
    assert!(melody.windows(2).all(|w| w[1].2 > w[0].2), "rising: {melody:?}");
    assert!(melody.iter().all(|m| in_key(&r, m.2)));
    assert_eq!((melody[0].2 as i32, melody.last().unwrap().2 as i32), (cx.tonic, cx.tonic + 24), "from the tonic to two octaves above");
    // it plays: each note goes down on its step of the grid (a frame is 3.2 ticks), in order, and again next bar
    let bar0 = r.eng.now() - r.eng.now().rem_euclid(BAR_TICKS);
    let mut heard: Vec<(i64, u8)> = Vec::new();
    let mut prev: Vec<u8> = r.held(3);
    for _ in 0..236 {
        r.idle(1);
        let now = r.held(3);
        for n in &now {
            if !prev.contains(n) {
                heard.push((r.eng.now() - bar0, *n));
            }
        }
        prev = now;
    }
    let first: Vec<u8> = heard.iter().filter(|h| h.0 < BAR_TICKS).map(|h| h.1).collect();
    let second: Vec<u8> = heard.iter().filter(|h| h.0 >= BAR_TICKS).map(|h| h.1).collect();
    let want: Vec<u8> = melody.iter().map(|m| m.2).collect();
    assert!(first == want || first == want[1..], "the bar plays the line: {first:?} of {want:?}");
    assert!(second.len() >= want.len() - 1 && second.iter().all(|n| want.contains(n)), "and plays it again: {second:?}");
    for (t, n) in heard.iter().filter(|h| h.0 >= BAR_TICKS) {
        let step = melody.iter().find(|m| m.2 == *n).unwrap().0 as i64 * 24;
        let late = (t - BAR_TICKS - step).rem_euclid(BAR_TICKS);
        assert!(late <= 12, "note {n} is {late} ticks after its step");
    }
    assert!(r.peak > 0.02);
    // KEEP keeps it
    r.to_bar_plus(8);
    r.app.keep(1);
    r.idle(4);
    let kept: Vec<u8> = r.lp(3).notes().iter().map(|n| n.note).collect();
    assert!(kept.len() >= want.len() - 1 && kept.windows(2).all(|w| w[1] > w[0]), "kept {kept:?} of {want:?}");
    // a new line takes over at the next bar line; a short one leaves the rest of the bar empty
    draw_line(&mut r, 0.26, 0.9, 0.49, 0.9);
    assert!(r.app.surfaces[3].draw.pending);
    r.to_bar_plus(0);
    r.idle(1);
    let cx = r.app.ctx(3);
    let melody = r.app.surfaces[3].draw.melody(&cx);
    assert_eq!(melody.len(), 1, "a level line is one long note: {melody:?}");
    assert_eq!((melody[0].0, melody[0].1), (4, 4), "the second beat, four steps long");
    // CLEAR
    let (x, y) = at((CLEAR.0 + 50) as f32, (CLEAR.1 + 24) as f32);
    r.touch(x, y, 1);
    r.idle(130);
    assert!(r.held(3).is_empty() && r.app.surfaces[3].draw.melody(&cx).is_empty());
    // a HITS lane: the rows are the eight hits, struck again on every step
    r.app.sh.t.set(model::lp(3, L_PADS), 1);
    r.app.sh.t.set(model::lp(3, L_VOICE), 0);
    draw_line(&mut r, 0.0, 0.05, 0.24, 0.05);
    r.to_bar_plus(0);
    let ons = note_ons(&mut r, 118, &Input::default());
    assert_eq!(ons.iter().map(|o| o.1).collect::<Vec<_>>(), vec![HIT_NOTES[0]; 4], "four kicks on the first four steps: {ons:?}");
}

#[test]
fn air_plays_the_key_from_the_left_hand_as_loud_as_the_right_hand_with_nothing_touched() {
    let mut r = in_mode(M_AIR);
    let hands = |l: f32, rr: f32, hold: bool| {
        let mut i = Input::default();
        i.grid[3] = hold;
        i.hands = [l, rr];
        i
    };
    // hands over the sensors do nothing to a lane that is not in the player's hands
    r.frames(10, &hands(0.3, 0.6, false));
    assert!(r.held(3).is_empty());
    // the lane held: left hand low = the tonic, and only with the right hand there
    r.frames(6, &hands(0.02 + 0.01, 0.0, true));
    assert!(r.held(3).is_empty(), "one hand alone makes no sound");
    r.frames(6, &hands(0.03, 0.6, true));
    let cx = r.app.ctx(3);
    assert_eq!(r.held(3), vec![cx.tonic as u8]);
    assert!(r.app.sh.glide[3].get() > 0.1, "the lane's own voice slides");
    // up the left hand's height: always a note of the key, two octaves in all, one note at a time (two for a frame)
    let mut seen = std::collections::BTreeSet::new();
    for k in 0..200 {
        r.frame(&hands(0.03 + 0.96 * k as f32 / 199.0, 0.6, true));
        let h = r.held(3);
        assert!((1..=2).contains(&h.len()), "{h:?}");
        assert!(h.iter().all(|n| in_key(&r, *n)));
        seen.extend(h);
    }
    assert_eq!(seen.len(), 15, "fifteen notes: two octaves of a seven-note scale and the tonic above");
    assert_eq!((*seen.first().unwrap() as i32, *seen.last().unwrap() as i32), (cx.tonic, cx.tonic + 24));
    // the right hand is the loudness of the lane
    let level = |r: &mut Rig, v: f32| {
        r.frames(30, &hands(0.5, v, true));
        r.peak = 0.0;
        r.frames(30, &hands(0.5, v, true));
        r.peak
    };
    let (soft, loud) = (level(&mut r, 0.2), level(&mut r, 0.9));
    assert!(loud > soft * 3.0 && soft > 0.0, "soft {soft} loud {loud}");
    // small quick movements of the right hand are vibrato, up to the row's amount; a still hand has none
    let mut most = 0.0f32;
    for k in 0..40 {
        r.frame(&hands(0.5, 0.6 + if k % 6 < 3 { 0.03 } else { -0.03 }, true));
        most = most.max(r.app.sh.lane_bend[3].get().abs());
    }
    assert!(most > 0.2 && most <= 0.5 + 1e-3, "vibrato of {most} semitones at 50 %");
    r.frames(80, &hands(0.5, 0.6, true));
    assert!(r.app.sh.lane_bend[3].get().abs() < 0.01);
    // the right hand away: the note stops
    r.frames(4, &hands(0.5, 0.0, true));
    assert!(r.held(3).is_empty());
    // what was played is kept: the notes, and the right hand's line as the loop's loudness
    r.to_bar_plus(8);
    for k in 0..100 {
        r.frame(&hands(0.1 + 0.6 * k as f32 / 99.0, 0.6, true));
    }
    r.to_bar_plus(8);
    r.app.keep(1);
    r.idle(4);
    let kept = r.lp(3);
    assert!(kept.n >= 3 && kept.has_ctl(1), "{}", r.app.status);
    // a touch on the surface holds the lane (the one thing a finger does here)
    let mut r = in_mode(M_AIR);
    let (x, y) = at(170.0, 150.0);
    r.touch(x, y, 1);
    assert_eq!(r.app.in_hands(), Some(3));
    r.frames(6, &hands(0.03, 0.6, false));
    assert_eq!(r.held(3).len(), 1);
}

#[test]
fn wheel_plays_the_chords_of_the_key_wider_as_the_finger_goes_out_and_the_hub_strums() {
    use modes::wheel::{chord_notes, chords, point, BANDS, CX, CY, HUB_R, RIM_R};
    let mut r = in_mode(M_WHEEL);
    let cx = r.app.ctx(3);
    assert_eq!(chords(&cx), 7);
    let t = cx.tonic as u8;
    // chord I, close to the hub: the triad on the tonic (A minor: A C E)
    let p = point(0.0, 60.0);
    let (x, y) = at(p.0, p.1);
    r.app.pointer(x, y);
    r.idle(3);
    assert_eq!(r.held(3), vec![t, t + 3, t + 7]);
    assert!(r.peak > 0.02);
    // dragged outward: WIDE adds the root an octave up, OPEN spreads it over two octaves; the row follows
    let p = point(0.02, (BANDS[0] + BANDS[1]) / 2.0);
    let (x, y) = at(p.0, p.1);
    r.app.pointer(x, y);
    r.idle(3);
    assert_eq!(r.held(3), vec![t, t + 3, t + 7, t + 12]);
    assert_eq!(r.app.sh.get(P_VOICING), 1);
    let p = point(0.02, (BANDS[1] + RIM_R) / 2.0);
    let (x, y) = at(p.0, p.1);
    r.app.pointer(x, y);
    r.idle(3);
    assert_eq!(r.held(3), vec![t, t + 7, t + 12, t + 15, t + 19]);
    assert!(r.held(3).iter().all(|n| in_key(&r, *n)));
    // dragging round does not change the chord, only out and in does
    let p = point(0.3, 60.0);
    let (x, y) = at(p.0, p.1);
    r.app.pointer(x, y);
    r.idle(3);
    assert_eq!(r.held(3), vec![t, t + 3, t + 7]);
    r.app.pointer(-1.0, -1.0);
    r.idle(3);
    assert!(r.held(3).is_empty(), "lifted: silence");
    // every chord round the wheel is made of notes of the key, and each is a different chord
    let mut roots = Vec::new();
    for k in 0..7 {
        let p = point(k as f32 / 7.0, 60.0);
        let (x, y) = at(p.0, p.1);
        r.app.pointer(x, y);
        r.idle(2);
        let h = r.held(3);
        assert_eq!(h, chord_notes(&cx, k, 0).0[..3].to_vec());
        assert!(h.iter().all(|n| in_key(&r, *n)), "chord {k}: {h:?}");
        roots.push(h[0]);
        r.app.pointer(-1.0, -1.0);
        r.idle(2);
    }
    assert!(roots.windows(2).all(|w| w[1] > w[0]));
    // the hub: the last chord (VII, close), one note after another, and it rings by itself
    assert!((HUB_R * 2.0) as i32 >= 48);
    let (x, y) = at(CX + 5.0, CY - 5.0);
    r.app.pointer(x, y);
    let mut counts = Vec::new();
    for _ in 0..8 {
        r.idle(1);
        counts.push(r.held(3).len());
    }
    r.app.pointer(-1.0, -1.0);
    assert!(counts.windows(2).all(|w| w[1] >= w[0]) && counts[0] < 3 && *counts.last().unwrap() == 3, "strummed from the lowest up: {counts:?}");
    r.idle(20);
    assert_eq!(r.held(3), chord_notes(&cx, 6, 0).0[..3].to_vec(), "it rings with the finger gone");
    r.idle(40);
    assert!(r.held(3).is_empty());
    // the play pads pick chords too, in the row's voicing, and play no notes of their own
    r.app.sh.t.set(P_VOICING, 1);
    r.frames(3, &pads(&[3, 8]));
    assert_eq!(r.held(3), vec![t, t + 3, t + 7, t + 12]);
    r.frames(3, &pads(&[3]));
    assert!(r.held(3).is_empty());
    // KEEP keeps a chord played
    let mut r = in_mode(M_WHEEL);
    let p = point(4.0 / 7.0, 60.0);
    let (x, y) = at(p.0, p.1);
    r.app.pointer(x, y);
    r.idle(40);
    r.app.pointer(-1.0, -1.0);
    r.to_bar_plus(8);
    r.app.keep(1);
    r.idle(4);
    assert_eq!(r.lp(3).notes().iter().map(|n| n.note).collect::<Vec<_>>(), chord_notes(&cx, 4, 0).0[..3].to_vec(), "{}", r.app.status);
}

#[test]
fn reel_stops_scrubs_and_reverses_the_loop_by_hand_and_lets_it_go_back_in_time() {
    use modes::reel::{State, CX, CY};
    // no loop: it says so and does nothing
    let mut r = in_mode(M_REEL);
    r.app.toggle_play();
    let (x, y) = at(CX + 80.0, CY);
    r.app.pointer(x, y);
    r.idle(10);
    assert_eq!((head_kind(&r, 3), r.app.surfaces[3].reel.state), (H_FREE, State::Free));
    r.app.pointer(-1.0, -1.0);

    let mut r = with_loop(M_REEL);
    let on_reel = |turn: f32| at(CX + 80.0 * (turn * std::f32::consts::TAU).sin(), CY - 80.0 * (turn * std::f32::consts::TAU).cos());
    // a finger held still on the reel stops it: nothing more plays, the playhead stands
    r.to_bar_plus(30);
    let (x, y) = on_reel(0.25);
    r.app.pointer(x, y);
    r.idle(3);
    assert_eq!((head_kind(&r, 3), r.app.surfaces[3].reel.state), (H_STOP, State::Stop));
    let (from, pos) = (r.eng.now(), r.app.sh.out.pos[3].get());
    r.idle(100);
    assert!(remembered(&r, 3).iter().all(|h| h.0 <= from), "a stopped reel plays nothing");
    assert_eq!(r.app.sh.out.pos[3].get(), pos, "and stands where it was stopped");
    // lifted: it is back where the loop would have been
    r.app.pointer(-1.0, -1.0);
    r.idle(2);
    assert_eq!(head_kind(&r, 3), H_FREE);
    let back = r.eng.now();
    r.idle(130);
    let after: Vec<(i64, u8)> = remembered(&r, 3).into_iter().filter(|h| h.0 > back + 2).map(|h| (h.0, h.1)).collect();
    assert!(after.len() >= 4);
    for (on, note) in &after {
        assert_eq!((on.rem_euclid(TPB), *note), (0, [69u8, 71, 72, 74][(on.rem_euclid(BAR_TICKS) / TPB) as usize]), "back in time: {after:?}");
    }
    // turning the reel scrubs: half a turn forward is half a bar, and the notes it passes are played, short
    r.to_bar_plus(10);
    let from = r.eng.now();
    for k in 0..=30 {
        let (x, y) = on_reel(0.1 + 0.5 * k as f32 / 30.0);
        r.app.pointer(x, y);
        r.idle(1);
    }
    assert_eq!((head_kind(&r, 3), r.app.surfaces[3].reel.state), (H_SCRUB, State::Scrub));
    r.idle(10);
    let p = r.app.sh.out.pos[3].get();
    assert!((p - 0.5).abs() < 0.08, "half a turn from the bar's start is the middle of the bar ({p})");
    let scrubbed: Vec<(i64, u8, Option<i64>)> = remembered(&r, 3).into_iter().filter(|h| h.0 > from).collect();
    assert_eq!(scrubbed.iter().map(|h| h.1).collect::<Vec<_>>(), vec![71, 72], "the two beats the hand passed: {scrubbed:?}");
    assert!(scrubbed.iter().all(|h| h.2.is_some_and(|l| l <= super::engine::SCRUB_LEN)), "{scrubbed:?}");
    // and back again, backward
    let from = r.eng.now();
    for k in 0..=30 {
        let (x, y) = on_reel(0.6 - 0.5 * k as f32 / 30.0);
        r.app.pointer(x, y);
        r.idle(1);
    }
    r.idle(10);
    let scrubbed: Vec<u8> = remembered(&r, 3).into_iter().filter(|h| h.0 > from).map(|h| h.1).collect();
    assert_eq!(scrubbed, vec![72, 71], "backward: the same beats the other way round");
    // a slow lift is not a flick
    r.app.pointer(-1.0, -1.0);
    r.idle(2);
    assert_eq!(r.app.surfaces[3].reel.state, State::Free);
    // a quick turn backward as the finger lifts: reverse, until the reel is touched again
    r.to_bar_plus(10);
    for k in 0..6 {
        let (x, y) = on_reel(0.5 - 0.03 * k as f32);
        r.app.pointer(x, y);
        r.idle(1);
    }
    r.app.pointer(-1.0, -1.0);
    r.idle(2);
    assert_eq!((head_kind(&r, 3), r.app.surfaces[3].reel.state), (H_REVERSE, State::Reverse));
    let from = r.eng.now();
    r.idle(125);
    let rev: Vec<u8> = remembered(&r, 3).into_iter().filter(|h| h.0 > from).map(|h| h.1).collect();
    assert!(rev.len() >= 4, "{rev:?}");
    assert!(rev.windows(2).all(|w| (w[0], w[1]) == (69, 74) || w[1] < w[0]), "the notes come in reverse order: {rev:?}");
    let (x, y) = on_reel(0.2);
    r.touch(x, y, 1);
    r.idle(2);
    assert_eq!((head_kind(&r, 3), r.app.surfaces[3].reel.state), (H_FREE, State::Free));
    // what the hand did is kept: a bar in reverse becomes the loop
    for k in 0..6 {
        let (x, y) = on_reel(0.5 - 0.03 * k as f32);
        r.app.pointer(x, y);
        r.idle(1);
    }
    r.app.pointer(-1.0, -1.0);
    r.idle(130);
    r.to_bar_plus(8);
    r.app.sh.t.set(P_PULL, 0);
    r.app.keep(1);
    r.idle(4);
    let kept: Vec<u8> = r.lp(3).notes().iter().map(|n| n.note).collect();
    assert_eq!(kept.len(), 4, "{kept:?}: {}", r.app.status);
    let mut sorted = kept.clone();
    sorted.sort();
    assert_eq!(sorted, vec![69, 71, 72, 74]);
    assert_ne!(kept, vec![69, 71, 72, 74], "kept as it was played, backward");
}

#[test]
fn every_new_mode_paints_its_surface_and_the_app_stays_silent_until_it_is_played() {
    for mode in [M_CHOP, M_ORBIT, M_DRAW, M_AIR, M_WHEEL, M_REEL] {
        let mut r = in_mode(mode);
        let a = r.app.paint();
        r.app.sh.t.set(lp(3, L_MODE), M_PADS);
        r.idle(2);
        let b = r.app.paint();
        assert!(differing(&a, &b, W).len() > 1500, "mode {mode} has a picture of its own");
        r.app.sh.t.set(lp(3, L_MODE), mode);
        r.idle(300);
        assert_eq!(r.peak, 0.0, "mode {mode}: nothing sounds by itself");
        // nothing a mode draws is outside its surface (the MODE row and its dots are the panel's)
        r.app.sh.put_loop(3, &four_beats());
        r.idle(2);
        let a = r.app.paint();
        r.app.sh.t.set(lp(3, L_MODE), M_GLIDE);
        r.idle(2);
        let b = r.app.paint();
        for (x, y) in differing(&a, &b, W) {
            let inside = x >= modes::AX && x < modes::AX + modes::AW && y >= modes::AY && y < modes::AY + modes::AH;
            let panel = x >= PX0 && y >= MODE_Y;
            // (the top bar and the timeline move with time between two pictures)
            let bar = y < 100;
            assert!(inside || panel || bar, "mode {mode} draws at {x},{y}, outside its surface");
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// with the real buses: a lane plays another instrument and takes its sound back
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_lane_plays_another_instrument_over_the_note_bus_and_takes_its_sound_from_the_audio_bus() {
    let (modbus, mixer, bus, notes) = (Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), Arc::new(NoteBus::new()));
    // a stand-in instrument: an inbox on the note bus, an output on the audio bus, one modulation input
    let slot = notes.declare_instrument("thing", "Thing").unwrap();
    bus.declare("thing", "Thing");
    let thing_out = bus.register("Thing");
    let thing_cut = modbus.register("Thing: Cutoff");
    let mut app = EncoreApp::new(Arc::clone(&modbus), mixer, Arc::clone(&bus), Some(Arc::clone(&notes)), Arc::new(Clock::new()));
    app.sh.t.set(P_BAND, 0);
    app.load_band();
    let mut proc = app.audio_processor().unwrap();
    let mut peak = |proc: &mut Box<dyn AudioProcessor>, n: usize| {
        let mut p = 0.0f32;
        for _ in 0..n {
            let mut buf = vec![0.0f32; 512];
            proc.process(&mut buf, 2, SR);
            p = buf.iter().fold(p, |m, x| m.max(x.abs()));
        }
        p
    };
    // lane 4 plays its own voice: a pad is heard, and nothing reaches the instrument
    let hold = pads(&[3, 8]);
    for _ in 0..3 {
        app.tick(&hold);
    }
    assert!(peak(&mut proc, 40) > 0.02);
    let mut view = crate::note_bus::NoteView::default();
    notes.inbox(slot).unwrap().poll(&mut view);
    assert!(!view.any());
    app.tick(&pads(&[3]));
    peak(&mut proc, 1500);
    // "Plays" set to the instrument: the same pad now sends it the note, and the lane's own voice is silent
    app.sh.t.set(P_LANE, 3);
    assert!(app.routes[3].set_by_label("Thing"), "the instrument is in the Plays list");
    assert_eq!(app.lane_name(3), "THING");
    for _ in 0..10 {
        app.tick(&hold);
    }
    assert!(peak(&mut proc, 40) < 1e-4, "the instrument makes no sound yet, and the lane's own voice is off");
    notes.inbox(slot).unwrap().poll(&mut view);
    let note = app.pad_note(3, 0) as usize;
    assert!(view.keys[note] > 0, "the instrument holds the pad's note");
    // AUTO: the lane listens to the instrument's output; its sound comes out of Encore
    assert_eq!(app.hears(3), bus.index_of("Thing").unwrap());
    assert_eq!(app.audio_input_source(3), Some(bus.index_of("Thing")));
    *thing_out.lock().unwrap() = (0..256).map(|i| (i as f32 * 0.3).sin() * 0.4).collect();
    assert!(peak(&mut proc, 40) > 0.05, "the instrument is heard through the lane");
    // the lane's tone filter works on it
    let open = peak(&mut proc, 40);
    app.sh.t.set(lp(3, L_TONE), 0);
    peak(&mut proc, 40);
    let shut = peak(&mut proc, 40);
    assert!(shut < open * 0.2, "tone at 0: {shut} against {open}");
    app.sh.t.set(lp(3, L_TONE), 100);
    // a hand set to APP INPUT moves the instrument's own input
    app.sh.t.set(lp(3, L_HANDR), T_APP);
    app.adjust(Row::AppIn, 1, false);
    assert_eq!(app.appin[3], "Thing: Cutoff");
    let mut hand = hold;
    hand.hands = [0.0, 0.6];
    for _ in 0..10 {
        app.tick(&hand);
    }
    peak(&mut proc, 4);
    assert!((thing_cut.get() - 0.6).abs() < 1e-3, "the instrument's input reads the hand ({})", thing_cut.get());
    for _ in 0..3 {
        app.tick(&hold);
    }
    peak(&mut proc, 4);
    assert_eq!(thing_cut.get(), 0.0, "and is let go with the hand");
    // letting go of the pad lets go of the note
    for _ in 0..3 {
        app.tick(&Input::default());
    }
    peak(&mut proc, 4);
    notes.inbox(slot).unwrap().poll(&mut view);
    assert_eq!(view.keys[note], 0);
    // the state names what the lane plays, hears and moves
    let saved = app.instance_params();
    let find = |l: &str| saved.iter().find(|p| p.label == l).map(|p| p.value.clone()).unwrap();
    assert_eq!((find("Lane 4 plays"), find("Lane 4 hears"), find("Lane 4 app input")), ("Thing".to_string(), "AUTO".to_string(), "Thing: Cutoff".to_string()));
    // an input patched from outside (the Patch map) is a lane's input too
    assert!(app.set_audio_input(0, bus.index_of("Thing")));
    assert_eq!(app.hears(0), bus.index_of("Thing").unwrap());
    assert!(!app.set_audio_input(4, None));
}
