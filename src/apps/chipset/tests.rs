//! The app around the engine: silent at open, the first note sounds, every view paints, every touch target is big enough
//! and works, presets round-trip, "Plays" comes first, the SNAP layout, and what each picture costs.

use super::engine::*;
use super::model::*;
use super::shared::*;
use super::snap::*;
use super::ui::*;
use super::*;
use crate::app::{App, Input};
use crate::snap_input::{Key, Keys, SnapApp};

pub struct Rig {
    pub app: ChipsetApp,
    pub eng: Box<Engine>,
    pub heard: Vec<f32>,
}

impl Rig {
    pub fn new() -> Rig {
        Rig { app: ChipsetApp::bare(), eng: Engine::new(48_000.0), heard: Vec::new() }
    }
    pub fn frame(&mut self, input: &Input) {
        self.app.tick(input);
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        for _ in 0..6 {
            self.eng.run_block(&self.app.sh, &mut l, &mut r);
            for i in 0..128 {
                self.heard.push((l[i] + r[i]) * 0.5);
            }
        }
    }
    pub fn frames(&mut self, n: usize, input: &Input) {
        for _ in 0..n {
            self.frame(input);
        }
    }
    pub fn rms_since(&self, from: usize) -> f32 {
        let x = &self.heard[from.min(self.heard.len())..];
        (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
    }
}

fn pad(i: usize) -> Input {
    let mut inp = Input::default();
    inp.grid[i] = true;
    inp
}

fn lit(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|p| p[0] > 12 || p[1] > 12 || p[2] > 12).count()
}

fn colours(px: &[u8]) -> usize {
    let mut seen = std::collections::HashSet::new();
    for p in px.chunks_exact(4) {
        seen.insert((p[0] >> 4, p[1] >> 4, p[2] >> 4));
    }
    seen.len()
}

#[test]
fn it_opens_silent() {
    let mut r = Rig::new();
    r.frames(30, &Input::default());
    assert!(r.rms_since(0) < 1e-6);
    assert!(r.app.sh.keys.iter().all(|k| k.load(Relaxed) == 0));
}

#[test]
fn the_first_pad_sounds_and_letting_go_ends_it() {
    let mut r = Rig::new();
    r.frames(2, &Input::default());
    let at = r.heard.len();
    r.frames(20, &pad(5));
    assert!(r.rms_since(at) > 0.01, "a pad plays: {}", r.rms_since(at));
    let at = r.heard.len();
    r.frames(60, &Input::default());
    let tail = r.heard.len() - 4000;
    assert!(r.rms_since(tail) < 1e-3, "and stops: {}", r.rms_since(at));
}

#[test]
fn the_pads_play_the_scale_lowest_first_and_the_drum_kit_in_drums_mode() {
    let mut r = Rig::new();
    let notes: Vec<i32> = (0..16).map(|p| r.app.pad_note_of(p)).collect();
    let mut by_rank: Vec<(usize, i32)> = (0..16).map(|p| (crate::pad_order::rank(p), notes[p])).collect();
    by_rank.sort();
    assert!(by_rank.windows(2).all(|w| w[1].1 > w[0].1), "{by_rank:?}");
    let mask = ScaleMask::new(r.app.sh.get(P_SCALE), r.app.sh.get(P_ROOT));
    assert!(notes.iter().all(|n| mask.has(*n)), "every pad is in the scale");
    r.app.sh.t.set(P_KEYS, 2);
    assert!((0..16).map(|p| r.app.pad_note_of(p)).all(|n| (36..52).contains(&n)));
}

#[test]
fn a_midi_key_and_the_pitch_bend_reach_the_engine() {
    let mut r = Rig::new();
    let mut inp = Input::default();
    inp.midi_keys.0[64] = 90;
    inp.pitch_bend = 0.5;
    r.frames(10, &inp);
    assert_eq!(r.app.sh.keys[64].load(Relaxed), 90);
    assert!((r.app.sh.bend.get() - 0.5).abs() < 1e-6);
    r.frames(2, &Input::default());
    assert_eq!(r.app.sh.keys[64].load(Relaxed), 0);
}

#[test]
fn plays_comes_first_and_the_registry_rows_line_up() {
    let r = Rig::new();
    let rows = r.app.slint_rows();
    assert_eq!(rows[0].0, "Plays");
    assert_eq!(rows.len(), r.app.slint_row_shapes().len());
    assert_eq!(ROWS.iter().filter(|x| matches!(x, Row::P(_))).count(), NP, "every setting has a row");
    let mut seen = std::collections::HashSet::new();
    for x in ROWS.iter() {
        assert!(seen.insert(format!("{x:?}")));
    }
}

#[test]
fn every_view_paints_something_plausible() {
    for theme in 0..4 {
        let mut r = Rig::new();
        r.app.sh.t.set(P_THEME, theme);
        for view in 0..NVIEWS {
            r.app.set_view(view);
            for crt in 0..3 {
                r.app.sh.t.set(P_CRT, crt);
                let mut at = 0;
                for f in 0..40 {
                    let inp = if f < 30 { pad(f % 16) } else { Input::default() };
                    r.frame(&inp);
                    at = f;
                }
                let _ = at;
                let px = r.app.paint();
                assert_eq!(px.len(), (W * H * 4) as usize);
                let n = lit(&px);
                assert!(n > 2500, "view {view} theme {theme} crt {crt}: only {n} lit pixels");
                assert!(colours(&px) > 6, "view {view} theme {theme}: flat");
                // the background is black: the corner of the plot is not a fill
                let corner = ((PY + 2) * W + W - 3) as usize * 4;
                assert!(px[corner] < 60 && px[corner + 1] < 60 && px[corner + 2] < 60, "view {view} corner {:?}", &px[corner..corner + 3]);
                // one accent: the theme's colour is on the screen, and no other theme's is
                let has = |rgb: u32| px.chunks_exact(4).any(|p| p[0] == (rgb >> 16) as u8 && p[1] == (rgb >> 8) as u8 && p[2] == rgb as u8);
                for (k, t) in THEMES_RGB.iter().enumerate() {
                    assert_eq!(has(t.accent), k == theme as usize, "view {view} theme {theme}: accent {} on screen", t.name);
                }
            }
        }
    }
}

#[test]
fn the_settings_sheet_paints_every_page() {
    let mut r = Rig::new();
    r.app.menu = true;
    for g in [0usize, 12, 24, 36] {
        r.app.focus = g;
        r.frame(&Input::default());
        let px = r.app.paint();
        assert!(lit(&px) > 3000, "page of row {g}");
    }
}

#[test]
fn every_touch_target_is_at_least_48_px_each_way() {
    for view in 0..NVIEWS {
        for menu in [false, true] {
            let hs = hits(view, menu, 12);
            for (i, h) in hs.iter().enumerate() {
                assert!(h.w >= 48.0 && h.h >= 48.0, "view {view} menu {menu}: {:?} is {}x{}", h.id, h.w, h.h);
                assert!(h.x >= 0.0 && h.y >= 0.0 && h.x + h.w <= W as f32 && h.y + h.h <= H as f32, "{:?} is off the picture", h.id);
                for o in &hs[i + 1..] {
                    let apart = h.x + h.w <= o.x || o.x + o.w <= h.x || h.y + h.h <= o.y || o.y + o.h <= h.y;
                    assert!(apart, "view {view} menu {menu}: {:?} and {:?} overlap", h.id, o.id);
                }
            }
        }
    }
    for drums in [false, true] {
        for i in 0..key_count(drums) {
            let (_, _, w, h) = key_rect(i, drums);
            assert!(w >= 48 && h >= 48);
        }
    }
}

fn tap(r: &mut Rig, x: f32, y: f32) {
    r.app.pointer(x, y);
    r.app.pointer(-1.0, -1.0);
    r.frame(&Input::default());
}

fn centre(h: &Hit) -> (f32, f32) {
    (h.x + h.w / 2.0, h.y + h.h / 2.0)
}

#[test]
fn the_bars_and_the_sheet_respond_to_a_touch() {
    let mut r = Rig::new();
    for i in 0..NVIEWS {
        let h = hits(0, false, 12).into_iter().find(|h| h.id == HitId::Tab(i)).unwrap();
        let (x, y) = centre(&h);
        tap(&mut r, x, y);
        assert_eq!(r.app.view(), i);
    }
    let find = |view, id| hits(view, false, 12).into_iter().find(|h| h.id == id).unwrap();
    let before = r.app.sh.get(P_VOICE);
    let (x, y) = centre(&find(0, HitId::VoiceNext));
    tap(&mut r, x, y);
    assert_eq!(r.app.sh.get(P_VOICE), before + 1);
    let (x, y) = centre(&find(0, HitId::VoicePrev));
    tap(&mut r, x, y);
    assert_eq!(r.app.sh.get(P_VOICE), before);
    // KEYS is one segmented control: a touch on a segment chooses it
    let keys = find(0, HitId::Keys);
    for k in [2, 1, 0] {
        tap(&mut r, keys.x + keys.w * (k as f32 + 0.5) / 3.0, keys.y + keys.h / 2.0);
        assert_eq!(r.app.sh.get(P_KEYS), k);
    }
    // the theme and the look are settings (and SELECT and the stick click): the sheet's rows change them
    let (theme, look) = (r.app.sh.get(P_THEME), r.app.sh.get(P_CRT));
    r.app.adjust(Row::P(P_THEME), 1, false);
    r.app.adjust(Row::P(P_CRT), 1, false);
    assert!(r.app.sh.get(P_THEME) != theme && r.app.sh.get(P_CRT) != look);
    // the macro editor's two segmented controls
    r.app.set_view(3);
    let (ins, mode) = (find(3, HitId::MacInstr), find(3, HitId::MacMode));
    tap(&mut r, ins.x + ins.w * 0.75, ins.y + 24.0);
    assert_eq!(r.app.mac_instr, 1);
    tap(&mut r, mode.x + mode.w * 0.625, mode.y + 24.0);
    assert_eq!(r.app.mac_mode, 2);
    let line = find(3, HitId::MacLine(2));
    let (x, y) = centre(&line);
    tap(&mut r, x, y);
    assert_eq!(r.app.mac_line, 2);
    r.app.set_view(0);
    let (x, y) = centre(&find(0, HitId::Presets));
    tap(&mut r, x, y);
    assert!(r.app.take_preset_request());
    let (x, y) = centre(&find(0, HitId::Menu));
    tap(&mut r, x, y);
    assert!(r.app.menu);
    // a row: the first tap focuses it, a tap on its right half raises it
    let row = hits(0, true, 12).into_iter().find(|h| h.id == HitId::Row(1)).unwrap();
    tap(&mut r, row.x + 10.0, row.y + 10.0);
    assert_eq!(r.app.focus, 1);
    let v0 = r.app.sh.get(P_VOICE);
    tap(&mut r, row.x + row.w - 10.0, row.y + 10.0);
    assert_eq!(r.app.sh.get(P_VOICE), (v0 + 1) % voices::COUNT as i32);
    let close = hits(0, true, 12).into_iter().find(|h| h.id == HitId::Close).unwrap();
    let (x, y) = centre(&close);
    tap(&mut r, x, y);
    assert!(!r.app.menu);
}

#[test]
fn touching_a_key_plays_it_and_lifting_stops_it() {
    let mut r = Rig::new();
    r.app.set_view(1);
    r.frame(&Input::default());
    let (x, y, w, h) = key_rect(3, false);
    r.app.pointer((x + w / 2) as f32, (y + h / 2) as f32);
    r.frame(&Input::default());
    assert!(r.app.sh.keys.iter().any(|k| k.load(Relaxed) > 0));
    let at = r.heard.len();
    r.frames(10, &Input::default());
    assert!(r.rms_since(at) > 0.01);
    r.app.pointer(-1.0, -1.0);
    r.frame(&Input::default());
    assert!(r.app.sh.keys.iter().all(|k| k.load(Relaxed) == 0));
}

#[test]
fn drawing_on_the_wave_grid_changes_the_table() {
    let mut r = Rig::new();
    r.app.set_view(2);
    let before = r.app.sh.edit.wave_table();
    r.app.pointer((WG_X + 5 * WG_CW + 4) as f32, (WG_Y + 2 * WG_CH + 3) as f32);
    r.app.pointer((WG_X + 9 * WG_CW + 4) as f32, (WG_Y + 12 * WG_CH + 3) as f32);
    r.app.pointer(-1.0, -1.0);
    let after = r.app.sh.edit.wave_table();
    assert_ne!(before, after);
    assert_eq!(after[5], 13);
    assert_eq!(after[9], 3);
    assert!(after[6..9].windows(2).all(|w| w[1] <= w[0]), "a straight line was drawn between the touches: {after:?}");
}

#[test]
fn the_macro_editor_edits_values_markers_and_length() {
    let mut r = Rig::new();
    r.app.set_view(3);
    r.app.mac_line = M_VOL;
    let m0 = r.app.sh.edit.macro_of(0, M_VOL);
    // draw: the top of the area is the line's maximum
    r.app.pointer((MG_X + 3 * MG_CW + 4) as f32, (MG_Y + MG_RAIL + 4) as f32);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.app.sh.edit.macro_of(0, M_VOL).v[3], 15);
    // loop and release markers
    r.app.mac_mode = 1;
    r.app.pointer((MG_X + 2 * MG_CW + 4) as f32, (MG_Y + 10) as f32);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.app.sh.edit.macro_of(0, M_VOL).loop_at, 2);
    r.app.mac_mode = 2;
    r.app.pointer((MG_X + 6 * MG_CW + 4) as f32, (MG_Y + 10) as f32);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.app.sh.edit.macro_of(0, M_VOL).rel_at, 6);
    // end
    r.app.mac_mode = 3;
    r.app.pointer((MG_X + 8 * MG_CW + 4) as f32, (MG_Y + 10) as f32);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.app.sh.edit.macro_of(0, M_VOL).len, 9);
    assert_ne!(m0, r.app.sh.edit.macro_of(0, M_VOL));
    // and it sounds different: a held note follows the edited line
    r.app.mac_mode = 0;
    r.app.sh.t.set(P_VEL, 0);
    r.app.sh.t.set(P_PRESS, 0);
    r.app.sh.edit.put_macro(0, M_VOL, &Macro::new(&[15, 8, 2], 2, NONE));
    r.frames(2, &Input::default());
    r.frames(30, &pad(0));
    assert_eq!(r.eng.ch[0].vol, 2, "the held note sits on the line's looped step");
}

#[test]
fn a_preset_round_trips_settings_wave_and_macros() {
    let mut a = ChipsetApp::bare();
    for (i, v) in [(P_VOICE, 4), (P_VOICING, 2), (P_CHORD, 3), (P_BITS, 4), (P_COLOUR, 2), (P_ECHO, 7), (P_SLIDE, -5), (P_THEME, 3)] {
        a.sh.t.set(i, v);
    }
    a.sh.load_voice();
    let mut w = [0u8; 32];
    for (i, x) in w.iter_mut().enumerate() {
        *x = ((i * 7) % 16) as u8;
    }
    a.sh.edit.set_wave(&w);
    a.sh.edit.put_macro(1, M_PIT, &Macro::new(&[3, -3, 6], 0, NONE));
    let saved = a.instance_params();
    let mut b = ChipsetApp::bare();
    b.restore_params(&saved);
    for i in 0..NP {
        if i != P_VIEW {
            assert_eq!(a.sh.get(i), b.sh.get(i), "{}", DEFS[i].label);
        }
    }
    assert_eq!(a.sh.edit.wave_table(), b.sh.edit.wave_table());
    for i in 0..INSTRS {
        for k in 0..MACROS {
            assert_eq!(a.sh.edit.macro_of(i, k), b.sh.edit.macro_of(i, k), "{i} {k}");
        }
    }
    // a factory preset has only the settings: the voice they name is loaded
    let only: Vec<Param> = saved.iter().filter(|p| p.norm.is_some()).cloned().collect();
    let mut c = ChipsetApp::bare();
    c.restore_params(&only);
    assert_eq!(c.sh.get(P_VOICE), 4);
    assert_eq!(c.sh.edit.macro_of(0, M_VOL), voices::voice(4).instr[0].m[M_VOL]);
}

#[test]
fn silence_lets_every_note_go() {
    let mut r = Rig::new();
    r.frames(10, &pad(3));
    assert!(r.eng.sounding());
    r.app.silence();
    r.frames(6, &Input::default());
    assert!(r.app.sh.keys.iter().all(|k| k.load(Relaxed) == 0));
    r.frames(30, &Input::default());
    assert!(r.rms_since(r.heard.len() - 3000) < 1e-3);
}

#[test]
fn disarming_stops_the_pads() {
    let mut r = Rig::new();
    let mut inp = pad(2);
    inp.performance_off = true;
    r.frames(10, &inp);
    assert!(r.app.sh.keys.iter().all(|k| k.load(Relaxed) == 0));
}

// ------------------------------------------------------------------------------------------------ the SNAP

fn snap_rig() -> Rig {
    let mut r = Rig::new();
    r.app.layout = SNAP;
    r
}

fn snap_press(r: &mut Rig, k: Key) {
    r.app.snap_tick(&Keys::default().with(k));
    r.frame_snap();
    r.frame_snap();
}

impl Rig {
    fn frame_snap(&mut self) {
        let (mut l, mut rr) = ([0.0f32; 128], [0.0f32; 128]);
        for _ in 0..6 {
            self.eng.run_block(&self.app.sh, &mut l, &mut rr);
        }
        self.app.live.read(&self.app.sh, true, true);
        self.app.vis.update(&self.app.live, 4, 1.0 / 60.0);
    }
}

#[test]
fn the_snap_pads_play_and_the_soft_keys_change_things() {
    let mut r = snap_rig();
    r.app.snap_tick(&Keys::default().with(Key::Pad(5)));
    assert!(r.app.sh.keys.iter().any(|k| k.load(Relaxed) > 0));
    r.app.snap_tick(&Keys::default());
    assert!(r.app.sh.keys.iter().all(|k| k.load(Relaxed) == 0));
    let v = r.app.sh.get(P_VOICE);
    snap_press(&mut r, Key::F(2));
    assert_eq!(r.app.sh.get(P_VOICE), v + 1);
    let k = r.app.sh.get(P_KEYS);
    snap_press(&mut r, Key::F(1));
    assert_ne!(r.app.sh.get(P_KEYS), k);
    // F1 moves the row, `-`/`+` change it
    snap_press(&mut r, Key::F(0));
    assert_eq!(r.app.snap_row(), P_SCALE);
    let s = r.app.sh.get(P_SCALE);
    snap_press(&mut r, Key::Plus);
    assert_eq!(r.app.sh.get(P_SCALE), s + 1);
    let a = r.app.sh.get(P_ALIAS);
    snap_press(&mut r, Key::Play);
    assert_ne!(r.app.sh.get(P_ALIAS), a);
}

#[test]
fn the_snap_paints_all_three_views_at_320_by_240() {
    let mut r = snap_rig();
    for v in 0..3 {
        r.app.snap.view = v;
        for f in 0..40 {
            r.app.snap_tick(&if f < 30 { Keys::default().with(Key::Pad((f % 16) as u8)) } else { Keys::default() });
            r.frame_snap();
        }
        let px = r.app.paint_snap();
        assert_eq!(px.len(), (SNAP_W * SNAP_H * 4) as usize);
        assert!(lit(&px) > 1500, "snap view {v}: {}", lit(&px));
        assert!(colours(&px) > 5);
    }
    if let crate::app::SlintExtra::Screen(s) = r.app.slint_extra() {
        assert_eq!((s.width, s.height), (320, 240));
    } else {
        panic!("a screen");
    }
}

// ------------------------------------------------------------------------------------------------ the cost

#[test]
fn each_picture_is_cheap_to_paint() {
    let mut r = Rig::new();
    r.frames(20, &pad(1));
    for view in 0..NVIEWS {
        r.app.set_view(view);
        r.frames(3, &pad(1));
        let t = std::time::Instant::now();
        for _ in 0..10 {
            let _ = r.app.paint();
        }
        let ms = t.elapsed().as_secs_f64() * 100.0;
        eprintln!("CHIPSET paint view {view} ({}): {ms:.2} ms", TABS[view]);
        assert!(ms < 60.0, "view {view} takes {ms} ms");
    }
}

#[test]
fn a_block_costs_little_even_in_eight_channels_with_every_effect() {
    let sh = Shared::new();
    sh.load_voice();
    sh.t.set(P_VOICING, 2);
    sh.t.set(P_CHORD, 4);
    sh.t.set(P_ECHO, 8);
    sh.t.set(P_SPACE, 9);
    sh.t.set(P_COLOUR, 2);
    sh.t.set(P_BITS, 4);
    sh.t.set(P_RATE, 3);
    for n in [48u8, 52, 55, 60, 64, 67, 72, 76] {
        sh.press(n, 100);
    }
    let mut e = Engine::new(48_000.0);
    let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
    for _ in 0..100 {
        e.run_block(&sh, &mut l, &mut r);
    }
    let t = std::time::Instant::now();
    let blocks = 2000;
    for _ in 0..blocks {
        e.run_block(&sh, &mut l, &mut r);
    }
    let per = t.elapsed().as_secs_f64() / blocks as f64;
    let budget = MAXB as f64 / 48_000.0;
    eprintln!("CHIPSET block of {MAXB}: {:.1} us = {:.2}% of the {:.2} ms it plays", per * 1e6, per / budget * 100.0, budget * 1e3);
    assert!(per < budget * 0.25, "a block takes {:.0}% of its own time", per / budget * 100.0);
}

/// The shell sends Down as +1 and Up as -1 (see `dpad_audit`): in the open sheet Down moves the focus down a row.
#[test]
fn down_moves_the_sheet_down_and_up_moves_it_up() {
    let mut r = Rig::new();
    r.app.menu = true;
    r.app.focus = 0;
    let mut down = Input::default();
    down.navigation_steps = 1;
    r.app.tick(&down);
    assert_eq!(r.app.focus, 1, "Down is the next row");
    r.app.tick(&down);
    assert_eq!(r.app.focus, 2);
    let mut up = Input::default();
    up.navigation_steps = -1;
    r.app.tick(&up);
    assert_eq!(r.app.focus, 1, "Up is the row before");
}
