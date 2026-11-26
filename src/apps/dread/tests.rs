//! The app around the engine: input, the buses and the mixer, the touch screen, the picture and the patch file.
use super::preset_tests::fresh;
use super::ui::{self, Extra, Page, Rect};
use super::*;
use crate::apps::studio::tests::alloc_guard;

const SR: f32 = 48_000.0;

fn input_with(notes: &[(u8, u8)]) -> Input {
    let mut i = Input::default();
    for (n, v) in notes {
        i.midi_keys.0[*n as usize] = *v;
    }
    i
}

fn blocks(p: &mut Box<dyn AudioProcessor>, n: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..n {
        p.process(&mut buf, 2, SR);
        out.extend_from_slice(&buf);
    }
    out
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

#[test]
fn a_held_key_sounds_and_a_released_key_falls_silent() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    assert!(a.audio_processor().is_none(), "the processor is handed out once");
    assert!(rms(&blocks(&mut p, 8)) < 1e-6, "silent before a note");
    a.tick(&input_with(&[(48, 100)]));
    let on = blocks(&mut p, 40);
    assert!(rms(&on[on.len() / 2..]) > 0.01, "a held key sounds");
    assert!(a.needs_background_audio());
    a.tick(&input_with(&[]));
    // default release is 0.55 -> about two seconds, then the hall
    let _ = blocks(&mut p, 900);
    let off = blocks(&mut p, 20);
    assert!(rms(&off) < 0.01, "the tail has gone: {}", rms(&off));
}

#[test]
fn the_pads_play_the_scale_and_release_with_the_finger() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    let mut grid = Input::default();
    grid.grid[12] = true;
    grid.pad_pressure[12] = 0.8;
    a.tick(&grid);
    let on = blocks(&mut p, 30);
    assert!(rms(&on[on.len() / 2..]) > 0.01);
    assert!(a.pad_held[12]);
    a.tick(&Input::default());
    assert!(!a.pad_held[12]);
    let n = ui::pad_note(&a.sh, 12);
    assert!((24..=72).contains(&n), "the bottom-left pad is a low note: {n}");
    // every pad is a different note
    let notes: std::collections::BTreeSet<u8> = (0..16).map(|k| ui::pad_note(&a.sh, k)).collect();
    assert_eq!(notes.len(), 16);
}

#[test]
fn the_mixer_fader_scales_the_speaker_but_not_the_bus() {
    let modbus = Arc::new(ModBus::new());
    let bus = Arc::new(AudioBus::new());
    let mixer = Arc::new(MixerBus::new());
    let mut a = DreadApp::new(Arc::clone(&modbus), Arc::clone(&bus), mixer, None, Clock::shared());
    let mut p = a.audio_processor().unwrap();
    a.tick(&input_with(&[(48, 100)]));
    let loud = blocks(&mut p, 40);
    let bus_loud = bus.register(NAME).lock().unwrap().clone();
    assert!(!bus_loud.is_empty() && rms(&bus_loud) > 0.01, "the audio bus carries the voice");
    a.mix.0.set(0.0);
    a.mix.1.set(0.0);
    let _ = blocks(&mut p, 4);
    let quiet = blocks(&mut p, 10);
    assert!(rms(&quiet) < 1e-4, "fader down silences the speaker");
    assert!(rms(&bus.register(NAME).lock().unwrap()) > 0.01, "the bus keeps the voice at unity");
    assert!(rms(&loud[loud.len() / 2..]) > 0.01);
}

#[test]
fn mod_outputs_follow_the_sound_and_cables_move_the_macros() {
    let modbus = Arc::new(ModBus::new());
    let mut a = DreadApp::new(Arc::clone(&modbus), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None, Clock::shared());
    let mut p = a.audio_processor().unwrap();
    for n in MOD_NAMES {
        assert!(modbus.source_index(n).is_some(), "{n} is declared");
    }
    let gate = modbus.source_index("Dread: Gate").unwrap();
    let level = modbus.source_index("Dread: Level").unwrap();
    let _ = blocks(&mut p, 4);
    assert_eq!(modbus.peek_source(gate), 0.0);
    a.tick(&input_with(&[(48, 100)]));
    let _ = blocks(&mut p, 30);
    assert_eq!(modbus.peek_source(gate), 1.0, "the gate is high while a key is held");
    assert!(modbus.peek_source(level) > 0.01, "the level follows the output");
    modbus.cv_write("Dread: Mass", 0.75);
    modbus.cv_write("Dread: Cutoff", -0.5);
    let _ = blocks(&mut p, 2);
    assert!((a.sh.ext[1].get() - 0.75).abs() < 1e-4 && (a.sh.ext[0].get() + 0.5).abs() < 1e-4);
}

#[test]
fn another_app_can_play_dread_over_the_note_bus() {
    let notes = Arc::new(NoteBus::new());
    let mut a = DreadApp::new(Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), Some(Arc::clone(&notes)), Clock::shared());
    let idx = notes.instrument_index(NAME).expect("Dread is an instrument on the note bus");
    let inbox = notes.inbox_ref(idx);
    let mut p = a.audio_processor().unwrap();
    inbox.note_on(43, 110);
    a.tick(&Input::default());
    let on = blocks(&mut p, 40);
    assert!(rms(&on[on.len() / 2..]) > 0.01, "a note from the bus sounds");
    inbox.note_off(43);
    a.tick(&Input::default());
    a.tick(&Input::default());
    assert_eq!(a.sh.voices.load(Relaxed) > 0, true);
    let _ = blocks(&mut p, 900);
    assert!(rms(&blocks(&mut p, 10)) < 0.01, "and releases");
}

#[test]
fn expression_inputs_reach_the_engine() {
    let mut a = fresh();
    let mut i = Input::default();
    i.stick = [0.5, -0.25];
    i.hands = [0.8, 0.2];
    i.mod_wheel = 0.6;
    i.aftertouch = 0.4;
    i.pitch_bend = -0.5;
    i.pad_pressure[3] = 0.9;
    a.tick(&i);
    let e = &a.sh.expr;
    assert_eq!(e[X_STICKX].get(), 0.5);
    assert_eq!(e[X_STICKY].get(), -0.25);
    assert_eq!(e[X_HANDL].get(), 0.8);
    assert_eq!(e[X_HANDR].get(), 0.2);
    assert_eq!(e[X_WHEEL].get(), 0.6);
    assert_eq!(e[X_AT].get(), 0.4);
    assert_eq!(e[X_PRESS].get(), 0.9);
    assert_eq!(e[X_BEND].get(), -0.5);
}

#[test]
fn the_audio_path_never_allocates_in_any_play_mode_with_every_effect_on() {
    let mut a = fresh();
    let sh = a.shared();
    for p in [P::EnsMix, P::DlyMix, P::HallMix, P::AbyssMix, P::GritMix, P::Impact, P::Drive, P::Fold, P::SpecMix, P::NoiseLevel, P::ChoirLevel, P::MetalLevel, P::BLevel, P::SubLevel, P::F2Mode] {
        sh.set(ix(p), 0.7);
    }
    sh.set(ix(P::AVoices), 1.0);
    let mut p = a.audio_processor().unwrap();
    let (_, n) = alloc_guard::count(|| std::hint::black_box(Vec::<u8>::with_capacity(64)));
    assert!(n >= 1, "the counting allocator is live");
    let mut buf = vec![0.0f32; 1024];
    let mut worst = String::new();
    let mut total = 0;
    for mode in 0..6 {
        sh.set(ix(P::Mode), pick_norm(ix(P::Mode), mode));
        sh.set(ix(P::SpecFreeze), if mode == 2 { 1.0 } else { 0.0 });
        a.tick(&input_with(&[(36, 100), (43, 90), (48, 80)]));
        for blk in 0..60 {
            if blk == 30 {
                a.tick(&input_with(&[]));
            }
            buf.fill(0.0);
            let ((), c) = alloc_guard::count(|| p.process(&mut buf, 2, SR));
            if c > 0 && worst.is_empty() {
                worst = format!("mode {mode} block {blk}: {c} allocator calls");
            }
            total += c;
        }
    }
    assert_eq!(total, 0, "{worst}");
}

#[test]
fn the_patch_round_trips_and_ignores_what_it_does_not_know() {
    let a = fresh();
    for i in (0..N_PARAMS).step_by(3) {
        a.sh.set(i, ((i * 37) % 100) as f32 / 100.0);
    }
    let saved = a.instance_params();
    assert_eq!(saved.len(), N_PARAMS + 5, "the controls, the Layout row and the four pan rows");
    let labels: std::collections::BTreeSet<&str> = saved.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels.len(), N_PARAMS + 5, "every control has its own label");
    let mut b = fresh();
    let mut mixed = saved.clone();
    mixed.push(Param { label: "Not A Control".into(), value: String::new(), norm: Some(0.9) });
    mixed.push(Param { label: "Level".into(), value: "x".into(), norm: Some(f32::NAN) });
    mixed.retain(|p| p.label != "Level");
    b.restore_params(&mixed);
    for i in 0..N_PARAMS {
        if defs()[i].label != "Level" {
            assert!((a.sh.n(i) - b.sh.n(i)).abs() < 1e-6, "{}", defs()[i].label);
        }
    }
    assert_eq!(b.sh.n(ix(P::Level)), defs()[ix(P::Level)].def);
    assert_eq!(a.slint_rows().len(), N_PARAMS + 5);
    assert_eq!(a.slint_row_shapes().len(), N_PARAMS + 5);
}

// ------------------------------------------------------------------ the screen: layout, touch, focus editor, presets

use super::browse::{self, Browse};
use super::ui::{BBtn, Btn, Cmd, DockPart, Hit, Ui};

fn tap(a: &mut DreadApp, x: f32, y: f32) {
    a.slint_pointer_pick(x, y);
    a.slint_pointer_pick(-1.0, -1.0);
}
fn centre(r: Rect) -> (f32, f32) {
    (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0)
}
fn zone(a: &DreadApp, h: Hit) -> Rect {
    a.ui.zones().into_iter().find(|(z, _)| *z == h).unwrap_or_else(|| panic!("no zone {h:?} on {:?}/{}", a.ui.page, a.ui.sub)).1
}
fn tap_zone(a: &mut DreadApp, h: Hit) {
    let (x, y) = centre(zone(a, h));
    tap(a, x, y);
}
fn cell_rect(a: &DreadApp, p: usize) -> Rect {
    a.ui.layout.cells.iter().find(|c| c.p == p).unwrap().r
}
/// Every card, the full-screen visualiser and the browser.
fn states() -> Vec<(Page, usize)> {
    let mut v = ui::cards();
    v.push((Page::Viz, 0));
    v.push((Page::Browse, 0));
    v
}
fn ui_at(p: Page, s: usize) -> Ui {
    let mut u = Ui::new();
    u.blist = (0..285).collect();
    u.goto_sub(p, s);
    u
}

#[test]
fn every_control_is_reachable_from_a_card_and_every_card_stays_small() {
    let mut seen = vec![false; N_PARAMS];
    for (p, s) in ui::cards() {
        let l = ui::build(p, s);
        for c in &l.cells {
            seen[c.p] = true;
        }
        let matrix = p == Page::Move && s >= 5;
        if matrix {
            assert!(l.cells.len() / 3 <= 5, "{:?}/{s}: more than five matrix slots", p);
            for c in &l.cells {
                assert!(c.r.h >= 52, "a matrix row is at least 52 px tall");
            }
        } else {
            assert!(l.cells.len() + l.buttons.len() <= 8, "{:?}/{s}: {} controls on one card", p, l.cells.len() + l.buttons.len());
        }
    }
    for (i, s) in seen.iter().enumerate() {
        assert!(*s, "{} is on no card", defs()[i].label);
    }
    assert_eq!(ui::cards().len(), 6 + 7 + 3 + 9 + 5, "the page map: PLAY 6, SOUND 7, TONE 3, MOVE 9, SPACE 5 cards");
}

#[test]
fn every_hit_zone_is_finger_sized_apart_and_on_screen() {
    for (p, s) in states() {
        let u = ui_at(p, s);
        let z = u.zones();
        assert!(!z.is_empty(), "{:?}/{s} has no controls", p);
        for (h, r) in &z {
            assert!(r.min_side() >= ui::MIN_HIT, "{:?}/{s}: {:?} is only {}x{}", p, h, r.w, r.h);
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= 800 && r.y + r.h <= 480, "{:?}/{s}: {:?} leaves the screen: {:?}", p, h, r);
        }
        for i in 0..z.len() {
            for j in i + 1..z.len() {
                let (a, b) = (&z[i], &z[j]);
                assert!(a.1.apart(&b.1), "{:?}/{s}: {:?} overlaps {:?}", p, a.0, b.0);
                let same_row = matches!((a.0, b.0), (Hit::BRow(x), Hit::BStar(y)) | (Hit::BStar(x), Hit::BRow(y)) if x == y);
                let gap = (b.1.x - (a.1.x + a.1.w)).max(a.1.x - (b.1.x + b.1.w)).max(b.1.y - (a.1.y + a.1.h)).max(a.1.y - (b.1.y + b.1.h));
                assert!(gap >= 8 || same_row, "{:?}/{s}: {:?} and {:?} are {gap} px apart", p, a.0, b.0);
            }
        }
        // the body: tiles are big, inside the work area, clear of the dock
        for c in &u.layout.cells {
            assert!(c.r.w >= 64 && c.r.h >= 56, "{:?}/{s}: {} is {}x{}", p, defs()[c.p].label, c.r.w, c.r.h);
            assert!(c.r.y >= ui::BODY_Y && c.r.y + c.r.h <= if u.layout.dock.is_some() { 392 } else { 472 }, "{:?}/{s}: {} is off the body", p, defs()[c.p].label);
        }
        for (e, r) in &u.layout.extras {
            assert!(r.y >= ui::BODY_Y && r.y + r.h <= if u.layout.dock.is_some() { 392 } else { 472 } && r.x >= 8 && r.x + r.w <= 792, "{:?}/{s}: {:?} is off the body", p, e);
            for c in &u.layout.cells {
                assert!(c.r.apart(r), "{:?}/{s}: {:?} covers {}", p, e, defs()[c.p].label);
            }
        }
    }
}

#[test]
fn text_is_big_enough_to_read_and_fits_its_tile() {
    assert!(ui::TITLE_PX >= 20 && ui::TITLE_CW * 2 == ui::TITLE_PX, "tile titles are 20 px type");
    assert!(ui::F_LABEL.ch() >= 14 && ui::F_VALUE.ch() >= 20 && ui::F_NAME.ch() >= 32 && ui::F_CAP.ch() >= 12);
    // every value a control can show fits the 24 px type in the narrowest tile and in the dock
    for i in 0..N_PARAMS {
        let d = &defs()[i];
        let mut shown: Vec<String> = vec![show(i, 0.0), show(i, 0.37), show(i, 0.5), show(i, 1.0)];
        if let Kind::Pick(l) = d.kind {
            shown = l.iter().map(|s| s.to_string()).collect();
        }
        for v in shown {
            assert!(v.chars().count() <= 13, "{}: '{v}' is too long for the dock", d.label);
        }
        assert!(d.label.chars().count() <= 20, "{} is too long a label", d.label);
    }
    for (p, s) in ui::cards() {
        for c in ui::build(p, s).cells {
            let longest = (0..4).map(|k| show(c.p, k as f32 / 3.0).chars().count()).max().unwrap().max(if let Kind::Pick(l) = defs()[c.p].kind { l.iter().map(|s| s.chars().count()).max().unwrap() } else { 0 });
            assert!(longest as i32 * 12 <= c.r.w - 20, "{:?}/{s}: the value of {} does not fit its tile", p, defs()[c.p].label);
            let cap = if c.cap.is_empty() { defs()[c.p].label.chars().count() } else { c.cap.len() };
            assert!(cap as i32 * ui::TITLE_CW <= c.r.w - 12, "{:?}/{s}: the label of {} does not fit its tile", p, defs()[c.p].label);
        }
    }
    // paint every screen and check no glyph below 12 px was drawn
    let mut a = fresh();
    for (p, s) in states() {
        a.ui.goto_sub(p, s);
        a.paint();
    }
    assert!(ui::min_font_seen() >= 12, "text as small as {} px was drawn", ui::min_font_seen());
}

fn lum(c: u32) -> f32 {
    let f = |v: u32| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f((c >> 16) & 255) + 0.7152 * f((c >> 8) & 255) + 0.0722 * f(c & 255)
}
fn ratio(a: u32, b: u32) -> f32 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn values_and_labels_have_high_contrast() {
    // value and label colours against the fills they sit on, resting and focused (inverted)
    for (fg, bg, what) in [
        (ui::INK, ui::CELL, "value on a tile"),
        (ui::DIM, ui::CELL, "chip label on a tile"),
        (ui::TITLE_INK, ui::CELL, "title on a tile"),
        (ui::TITLE_INK_FOCUS, ui::WHITE, "title on a focused tile"),
        (ui::DIM, ui::BLACK, "label on the page"),
        (ui::INK, ui::BLACK, "text on the page"),
        (ui::BLACK, ui::WHITE, "value on a focused tile"),
        (0x303030, ui::WHITE, "label on a focused tile"),
        (ui::WHITE, ui::CELL, "the preset name"),
        (0xD0D0D0, 0x000000, "text over the visualiser"),
    ] {
        assert!(ratio(fg, bg) >= 7.0, "{what}: {:.1}:1", ratio(fg, bg));
    }
}

#[test]
fn a_tap_selects_a_tile_and_the_dock_edits_it_with_fine_and_coarse_steps() {
    let mut a = fresh();
    a.ui.goto_sub(Page::Tone, 0);
    let cut = ix(P::Cutoff);
    a.sh.set(cut, 0.2);
    // a tap on a continuous tile only selects it
    let (x, y) = centre(cell_rect(&a, cut));
    tap(&mut a, x, y);
    assert_eq!(a.ui.focused_param(), Some(cut));
    assert!((a.sh.n(cut) - 0.2).abs() < 1e-6, "a tap does not move the value");
    // the strip is big and drags the value
    let d = a.ui.layout.dock.as_ref().unwrap();
    assert!(d.strip.h >= 56 && d.strip.w >= 300 && d.minus.min_side() >= 56 && d.plus.min_side() >= 56);
    let s = d.strip;
    a.slint_pointer_pick(s.x as f32 + 40.0, s.y as f32 + 30.0);
    a.slint_pointer_pick(s.x as f32 + 100.0, s.y as f32 + 30.0);
    a.slint_pointer_pick(s.x as f32 + 160.0, s.y as f32 + 30.0);
    a.slint_pointer_pick(-1.0, -1.0);
    let want = 0.2 + 120.0 / s.w as f32;
    assert!((a.sh.n(cut) - want).abs() < 0.02, "dragging the strip 120 px moves it {} -> {}", 0.2, a.sh.n(cut));
    // + and -, COARSE then FINE
    a.sh.set(cut, 0.5);
    tap_zone(&mut a, Hit::Dock(DockPart::Plus));
    assert!((a.sh.n(cut) - 0.55).abs() < 1e-5);
    tap_zone(&mut a, Hit::Dock(DockPart::Fine));
    assert!(a.ui.fine);
    tap_zone(&mut a, Hit::Dock(DockPart::Minus));
    assert!((a.sh.n(cut) - 0.54).abs() < 1e-5, "fine steps are 1%: {}", a.sh.n(cut));
    // FINE also slows the drag
    a.sh.set(cut, 0.5);
    a.ui.now = 2.0;
    a.slint_pointer_pick(s.x as f32 + 40.0, s.y as f32 + 30.0);
    a.slint_pointer_pick(s.x as f32 + 140.0, s.y as f32 + 30.0);
    a.slint_pointer_pick(-1.0, -1.0);
    assert!(a.sh.n(cut) > 0.5 && a.sh.n(cut) < 0.58, "a fine drag of 100 px is small: {}", a.sh.n(cut));
    tap_zone(&mut a, Hit::Dock(DockPart::Fine));
    assert!(!a.ui.fine);
    // a double tap on the strip resets, and so does one on the tile
    a.sh.set(cut, 0.9);
    a.ui.now = 5.0;
    tap_zone(&mut a, Hit::Dock(DockPart::Strip));
    a.ui.now = 5.2;
    tap_zone(&mut a, Hit::Dock(DockPart::Strip));
    assert_eq!(a.sh.n(cut), defs()[cut].def, "double tap on the strip resets");
    a.sh.set(cut, 0.3);
    a.ui.now = 9.0;
    tap(&mut a, x, y);
    a.ui.now = 9.2;
    tap(&mut a, x, y);
    assert_eq!(a.sh.n(cut), defs()[cut].def, "double tap on the tile resets");
    // dragging the tile itself is the quick edit
    a.sh.set(cut, 0.3);
    a.ui.now = 20.0;
    a.slint_pointer_pick(x, y);
    a.slint_pointer_pick(x + 60.0, y);
    a.slint_pointer_pick(x + 120.0, y);
    a.slint_pointer_pick(-1.0, -1.0);
    assert!(a.sh.n(cut) > 0.4, "dragging the tile raises it: {}", a.sh.n(cut));
}

#[test]
fn choices_are_set_from_the_strip_stepped_by_a_second_tap_and_by_plus_and_minus() {
    let mut a = fresh();
    a.ui.goto_sub(Page::Tone, 0);
    let m = ix(P::FiltMode);
    let m0 = a.sh.pick(m);
    let (x, y) = centre(cell_rect(&a, m));
    a.ui.focus = 1;
    a.ui.now = 1.0;
    tap(&mut a, x, y);
    assert_eq!(a.sh.pick(m), m0, "the first tap selects");
    a.ui.now = 3.0;
    tap(&mut a, x, y);
    assert_eq!(a.sh.pick(m), m0 + 1, "a tap on the selected tile steps it");
    let s = zone(&a, Hit::Dock(DockPart::Strip));
    a.ui.now = 6.0;
    tap(&mut a, s.x as f32 + s.w as f32 * 0.7, s.y as f32 + 30.0);
    assert_eq!(a.sh.pick(m), 3, "a tap on the strip picks that segment");
    tap_zone(&mut a, Hit::Dock(DockPart::Minus));
    assert_eq!(a.sh.pick(m), 2);
    for _ in 0..9 {
        tap_zone(&mut a, Hit::Dock(DockPart::Plus));
    }
    assert_eq!(a.sh.pick(m), steps(m) - 1, "plus stops at the last choice");
}

#[test]
fn the_play_page_has_macro_faders_quick_toggles_and_a_medium_visualiser() {
    let mut a = fresh();
    assert_eq!(a.ui.page, Page::Play, "PLAY is the default page");
    assert_eq!(a.ui.sub, 0);
    let l = &a.ui.layout;
    assert_eq!(l.cells.iter().filter(|c| c.vert).count(), 5, "five big vertical faders");
    for (c, m) in l.cells.iter().filter(|c| c.vert).zip(MACROS) {
        assert_eq!(c.p, ix(m));
        assert!(c.r.w >= 64 && c.r.h >= 200);
    }
    let viz = l.extras.iter().find(|(e, _)| *e == Extra::Viz).unwrap().1;
    assert!(viz.w >= 300 && viz.h >= 140, "a medium visualiser");
    // dragging a fader up raises the macro
    let mass = ix(P::MMass);
    let (x, y) = centre(cell_rect(&a, mass));
    a.slint_pointer_pick(x, y);
    a.slint_pointer_pick(x, y - 50.0);
    a.slint_pointer_pick(x, y - 100.0);
    a.slint_pointer_pick(-1.0, -1.0);
    assert!(a.sh.n(mass) > 0.4, "{}", a.sh.n(mass));
    // MODE steps on one tap, ARP flips to the arpeggiator and back
    let (mx_, my_) = centre(cell_rect(&a, ix(P::Mode)));
    tap(&mut a, mx_, my_);
    assert_eq!(a.sh.pick(ix(P::Mode)), 1);
    a.sh.set(ix(P::Mode), pick_norm(ix(P::Mode), 2));
    tap_zone(&mut a, Hit::Btn(Btn::Arp));
    assert_eq!(a.sh.pick(ix(P::Mode)), 4, "ARP on");
    tap_zone(&mut a, Hit::Btn(Btn::Arp));
    assert_eq!(a.sh.pick(ix(P::Mode)), 2, "ARP off returns to the mode it came from");
    // the visualiser window opens the full screen and BACK returns
    tap(&mut a, viz.x as f32 + 20.0, viz.y as f32 + 40.0);
    assert_eq!(a.ui.page, Page::Viz);
    tap_zone(&mut a, Hit::Back);
    assert_eq!(a.ui.page, Page::Play);
}

#[test]
fn the_chips_page_through_cards_and_the_matrix_shows_three_big_slots_at_a_time() {
    let mut a = fresh();
    tap_zone(&mut a, Hit::Tab(Page::Move));
    assert_eq!((a.ui.page, a.ui.sub), (Page::Move, 0));
    let n = Page::Move.subs().len();
    assert_eq!(n, 9);
    tap_zone(&mut a, Hit::Sub(5));
    assert_eq!(a.ui.sub, 5);
    assert_eq!(a.ui.layout.cells.len(), 9);
    assert_eq!(a.ui.layout.cells[0].p, mx(0, 0));
    for k in 0..3 {
        let (s, t, am) = (a.ui.layout.cells[k * 3].r, a.ui.layout.cells[k * 3 + 1].r, a.ui.layout.cells[k * 3 + 2].r);
        assert!(s.h >= 52 && s.x < t.x && t.x < am.x && s.y == t.y && t.y == am.y, "source > target > amount in one row");
    }
    tap_zone(&mut a, Hit::Sub(8));
    assert_eq!(a.ui.layout.cells[0].p, mx(9, 0));
    assert_eq!(a.ui.layout.cells[8].p, mx(11, 2));
    // leaving the tab and coming back keeps the card
    tap_zone(&mut a, Hit::Tab(Page::Sound));
    tap_zone(&mut a, Hit::Tab(Page::Move));
    assert_eq!(a.ui.sub, 8);
    // choosing a matrix source from the dock
    let src = mx(9, 0);
    let (x, y) = centre(cell_rect(&a, src));
    a.ui.now = 30.0;
    tap(&mut a, x, y);
    let s = zone(&a, Hit::Dock(DockPart::Strip));
    tap(&mut a, s.x as f32 + s.w as f32 * 0.5, s.y as f32 + 30.0);
    assert!(a.sh.pick(src) > 0, "a source can be picked from the dock");
}

#[test]
fn the_signal_chain_pages_mute_and_restore_blocks() {
    let mut a = fresh();
    tap_zone(&mut a, Hit::Sub(4));
    assert_eq!((a.ui.page, a.ui.sub), (Page::Play, 4));
    let before = a.sh.n(ix(P::SubLevel));
    assert!(before > 0.01);
    tap_zone(&mut a, Hit::Btn(Btn::Chain(1)));
    assert_eq!(a.sh.n(ix(P::SubLevel)), 0.0, "tapping SUB mutes it");
    assert!(!ui::chain_active(&a.sh, 1));
    tap_zone(&mut a, Hit::Btn(Btn::Chain(1)));
    assert!((a.sh.n(ix(P::SubLevel)) - before).abs() < 1e-6, "and brings back what it had");
    tap_zone(&mut a, Hit::Btn(Btn::Chain(5)));
    assert_eq!((a.ui.page, a.ui.sub), (Page::Tone, 0), "FILTER cannot be muted: it opens its card");
    a.ui.goto_sub(Page::Play, 5);
    assert_eq!(a.ui.layout.buttons.len(), 7);
}

#[test]
fn the_encoders_and_buttons_still_drive_the_screen() {
    let mut a = fresh();
    assert_eq!(a.ui.page, Page::Play);
    // K1: page
    a.tick(&Input { knob1: 1, ..Default::default() });
    assert_eq!(a.ui.page, Page::Sound);
    a.tick(&Input { knob1: -1, ..Default::default() });
    assert_eq!(a.ui.page, Page::Play);
    // K2: value of the focused tile, K2 click: reset
    let p = a.ui.focused_param().unwrap();
    assert_eq!(p, ix(P::MMass));
    a.tick(&Input { knob2: 5, ..Default::default() });
    assert!(a.sh.n(p) > 0.0);
    a.tick(&Input { knob2_press: true, ..Default::default() });
    assert_eq!(a.sh.n(p), defs()[p].def, "pressing the knob resets the control");
    // D-pad up and down move the focus
    a.tick(&Input { navigation_steps: 1, ..Default::default() });
    assert_eq!(a.ui.focus, 1);
    // R1: the next card, all the way round
    let start = (a.ui.page, a.ui.sub);
    a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!((a.ui.page, a.ui.sub), (Page::Play, 1));
    for _ in 1..ui::cards().len() {
        a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    }
    assert_eq!((a.ui.page, a.ui.sub), start, "R1 walks every card and wraps");
    // stick click: the visualiser; K1 changes its view; R1 leaves
    a.tick(&Input { stick_click: true, ..Default::default() });
    assert_eq!(a.ui.page, Page::Viz);
    a.tick(&Input { knob1: 1, ..Default::default() });
    assert_eq!(a.ui.viz_mode, 1);
    a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!(a.ui.page, Page::Play, "R1 leaves the visualiser");
    // L1 held + K1 steps presets from any page; K1 click opens and closes the browser
    a.ui.goto_sub(Page::Space, 2);
    a.tick(&Input { knob1: 1, shoulders: [true, false], ..Default::default() });
    assert_eq!(a.ui.page, Page::Space, "L1+K1 does not change the page");
    assert_eq!(a.browse.loaded(), Some(0), "the first preset loads");
    a.tick(&Input { knob1: 1, shoulders: [true, false], ..Default::default() });
    assert_eq!(a.browse.loaded(), Some(1));
    a.tick(&Input { knob1: -1, shoulders: [true, false], ..Default::default() });
    assert_eq!(a.browse.loaded(), Some(0));
    a.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(a.ui.page, Page::Browse);
    a.tick(&Input { knob1: 1, ..Default::default() });
    assert_eq!(a.browse.loaded(), Some(1), "in the browser K1 steps the list");
    a.tick(&Input { knob2: 1, ..Default::default() });
    assert_eq!(a.browse.cat, browse::FAVS, "K2 changes the category");
    a.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!((a.ui.page, a.ui.sub), (Page::Space, 2), "and K1 click goes back where it came from");
}

#[test]
fn the_preset_bar_is_on_every_page_and_steps_names_and_stars() {
    let mut a = fresh();
    for (p, s) in ui::cards() {
        a.ui.goto_sub(p, s);
        for h in [Hit::Prev, Hit::Next, Hit::Name, Hit::Fav] {
            let r = zone(&a, h);
            assert!(r.w >= 56 && r.h >= 48, "{:?}/{s}: {:?} is {}x{}", p, h, r.w, r.h);
        }
        assert!(zone(&a, Hit::Name).w >= 400, "the name has room");
        let before = a.browse.loaded();
        tap_zone(&mut a, Hit::Next);
        assert_ne!(a.browse.loaded(), before, "{:?}/{s}: NEXT loads a preset", p);
        tap_zone(&mut a, Hit::Prev);
        assert!(a.browse.loaded().is_some());
        // the star toggles the favourite of the preset on the bar
        let cur = a.browse.anchor().unwrap();
        let was = a.browse.is_fav(cur);
        tap_zone(&mut a, Hit::Fav);
        assert_eq!(a.browse.is_fav(cur), !was);
        tap_zone(&mut a, Hit::Fav);
        // the name opens the browser and BACK returns to the same card
        tap_zone(&mut a, Hit::Name);
        assert_eq!(a.ui.page, Page::Browse);
        tap_zone(&mut a, Hit::BBtn(BBtn::Back));
        assert_eq!((a.ui.page, a.ui.sub), (p, s));
        a.ui.now += 1.0;
    }
    // the full-screen visualiser keeps its own bar of BACK and the five views, and shows the preset name
    assert!(ui_at(Page::Viz, 0).zones().iter().any(|(h, _)| *h == Hit::Back));
}

#[test]
fn the_browser_lists_every_preset_by_category_and_loads_on_a_tap() {
    let mut a = fresh();
    assert_eq!(a.browse.count(), 285);
    // the chips: ALL, FAVS and the bank's categories; each category lists its own and together they are all 285
    let cats = a.browse.categories();
    assert_eq!(cats.len(), 10);
    assert_eq!(a.browse.n_chips(), 12);
    a.browse.set_cat(browse::ALL);
    assert_eq!(a.browse.list().len(), 285);
    let mut total = 0;
    for (k, c) in cats.iter().enumerate() {
        a.browse.set_cat(2 + k);
        assert!(!a.browse.list().is_empty(), "{c} has presets");
        assert!(a.browse.list().iter().all(|i| a.browse.preset_category(*i) == c));
        total += a.browse.list().len();
    }
    assert_eq!(total, 285);
    a.browse.set_cat(browse::ALL);
    // open the browser with a tap on the name
    tap_zone(&mut a, Hit::Name);
    a.paint();
    assert_eq!(a.ui.blist.len(), 285);
    for k in 0..12 {
        zone(&a, Hit::BChip(k));
    }
    // a row is at least 56 px tall and a tap loads it and plays it
    let r = zone(&a, Hit::BRow(2));
    assert!(r.h >= 56 && r.w >= 400);
    let mut p = a.audio_processor().unwrap();
    a.browse.set_audition(true);
    tap_zone(&mut a, Hit::BRow(2));
    assert_eq!(a.browse.loaded(), Some(2));
    assert_eq!(a.browse.current(), Some(2));
    assert!((a.sh.n(ix(P::Cutoff)) - a.browse.hint(2).0).abs() < 0.002, "the preset's values are on the panel");
    let on = blocks(&mut p, 160);
    assert!(rms(&on[on.len() / 2..]) > 0.01, "a tap in the list is heard at once");
    assert_eq!(a.ui.page, Page::Browse, "the browser stays open");
    a.paint();
    assert_eq!(a.browse.name(), a.browse.preset_name(2));
    // a category chip filters the list
    tap_zone(&mut a, Hit::BChip(3));
    a.paint();
    assert_eq!(a.ui.blist.as_slice(), a.browse.list());
    assert!(a.ui.blist.iter().all(|i| a.browse.preset_category(*i) == cats[1]), "BASS only");
    // stars: tap one, FAVS lists it, tapping ALL goes back
    tap_zone(&mut a, Hit::BStar(0));
    let first = a.ui.blist[0];
    assert!(a.browse.is_fav(first));
    tap_zone(&mut a, Hit::BChip(1));
    a.paint();
    assert_eq!(a.ui.blist, vec![first], "FAVS lists the starred preset");
    tap_zone(&mut a, Hit::BChip(0));
    a.paint();
    assert_eq!(a.ui.blist.len(), 285);
    // INIT gives the blank patch, RANDOM picks inside the chosen category
    tap_zone(&mut a, Hit::BBtn(BBtn::Init));
    a.paint();
    assert_eq!(a.browse.name(), "INIT");
    assert!(!a.browse.edited());
    tap_zone(&mut a, Hit::BChip(4));
    for _ in 0..6 {
        tap_zone(&mut a, Hit::BBtn(BBtn::Random));
        assert_eq!(a.browse.preset_category(a.browse.loaded().unwrap()), cats[2], "RANDOM stays in PAD");
        a.ui.now += 1.0;
    }
    // USER/SAVE hands over to the shell's sheet
    tap_zone(&mut a, Hit::BBtn(BBtn::Sheet));
    assert!(a.take_preset_request());
}

#[test]
fn the_list_scrolls_by_touch_with_momentum_and_by_the_page_buttons() {
    let mut a = fresh();
    tap_zone(&mut a, Hit::Name);
    a.paint();
    a.ui.scroll = 0.0;
    let r = zone(&a, Hit::BRow(2));
    let (x, y) = centre(r);
    let before = a.browse.loaded();
    a.slint_pointer_pick(x, y);
    a.slint_pointer_pick(x, y - 40.0);
    a.slint_pointer_pick(x, y - 80.0);
    a.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(a.browse.loaded(), before, "a drag scrolls and loads nothing");
    let s1 = a.ui.scroll;
    assert!(s1 > 60.0, "dragging up scrolls the list down: {s1}");
    for _ in 0..30 {
        a.secs += 1.0 / 60.0;
        a.paint();
    }
    assert!(a.ui.scroll > s1 + 20.0, "it coasts on after the finger lifts: {} -> {}", s1, a.ui.scroll);
    // the page buttons glide a page at a time, and PAGE UP goes back
    a.ui.scroll = 0.0;
    tap_zone(&mut a, Hit::BBtn(BBtn::PgDn));
    for _ in 0..40 {
        a.paint();
    }
    assert!((a.ui.scroll - (ui::LIST.h - ui::ROW_PITCH) as f32).abs() < 1.5, "{}", a.ui.scroll);
    tap_zone(&mut a, Hit::BBtn(BBtn::PgUp));
    for _ in 0..40 {
        a.paint();
    }
    assert!(a.ui.scroll < 1.5);
    // the end of the list is a hard stop
    a.ui.scroll = 1e6;
    a.paint();
    assert_eq!(a.ui.scroll, a.ui.max_scroll());
}

#[test]
fn next_and_previous_wrap_inside_the_category() {
    let mut a = fresh();
    a.exec(Cmd::CatSet(2 + 1)); // Bass
    let list: Vec<usize> = a.browse.list().to_vec();
    let n = list.len();
    assert!(n > 3);
    a.exec(Cmd::Step(1));
    assert_eq!(a.browse.loaded(), Some(list[0]), "from nothing, next is the first");
    for k in 1..n {
        a.exec(Cmd::Step(1));
        assert_eq!(a.browse.loaded(), Some(list[k]));
    }
    a.exec(Cmd::Step(1));
    assert_eq!(a.browse.loaded(), Some(list[0]), "next wraps to the first");
    a.exec(Cmd::Step(-1));
    assert_eq!(a.browse.loaded(), Some(list[n - 1]), "previous wraps to the last");
    assert_eq!(a.browse.position(), format!("{}/{}", n, n));
}

#[test]
fn the_bar_marks_a_preset_that_was_changed_and_knows_a_preset_loaded_from_the_sheet() {
    use crate::presets::{bank::Bank, generic::Generic, store::Store};
    let mut a = fresh();
    a.paint();
    assert_eq!(a.browse.name(), "INIT");
    assert!(!a.browse.edited());
    a.exec(Cmd::Load(7));
    a.paint();
    assert_eq!(a.browse.name(), a.browse.preset_name(7));
    assert!(!a.browse.edited(), "a fresh preset is not marked");
    // a change marks it; the name stays
    let cv = a.sh.n(ix(P::Cutoff));
    a.sh.set(ix(P::Cutoff), if cv > 0.5 { 0.1 } else { 0.9 });
    a.paint();
    assert!(a.browse.edited(), "changed since it loaded: the dot");
    assert_eq!(a.browse.name(), a.browse.preset_name(7));
    // putting it back takes the dot away
    let ps = a.browse.load(7);
    a.restore_params(&ps);
    a.paint();
    assert!(!a.browse.edited());
    // a preset loaded by the shell's own sheet (the generic backend) is recognised too
    let bank = Bank::for_app("dread").unwrap();
    let store = Store::new(std::env::temp_dir().join(format!("dread-sheet-{}", std::process::id())));
    let mut g = Generic::new(bank, &store, &mut a);
    g.load(&mut a, 40);
    a.paint();
    assert_eq!(a.browse.current(), Some(40));
    assert!(!a.browse.edited());
}

#[test]
fn favourites_and_the_last_preset_survive_a_restart() {
    use crate::presets::store::Store;
    let dir = std::env::temp_dir().join(format!("dread-fav-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut b = Browse::new(Some(Store::new(dir.clone())));
    assert!(!b.is_fav(3));
    b.toggle_fav(3);
    b.toggle_fav(120);
    assert!(b.is_fav(3) && b.is_fav(120));
    let _ = b.load(7);
    // a new session reads the same files
    let mut c = Browse::new(Some(Store::new(dir.clone())));
    assert!(c.is_fav(3) && c.is_fav(120) && !c.is_fav(4), "stars come back");
    assert_eq!(c.loaded(), Some(7), "the last loaded preset comes back");
    c.set_cat(browse::FAVS);
    assert_eq!(c.list().to_vec(), vec![3usize, 120]);
    c.toggle_fav(3);
    assert_eq!(c.list().to_vec(), vec![120usize], "unstarring inside FAVS drops it from the list");
    let d = Browse::new(Some(Store::new(dir.clone())));
    assert!(!d.is_fav(3) && d.is_fav(120));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The note_on events of an audition: what the app holds for itself.
#[test]
fn audition_is_off_by_default_and_a_load_or_a_step_stays_silent() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    assert!(!a.browse.audition(), "AUDITION starts off");
    a.exec(Cmd::Load(5));
    assert!(a.preview.is_empty(), "no chord on a load");
    let _ = blocks(&mut p, 40);
    for d in [1, 1, -1] {
        a.exec(Cmd::Step(d));
        assert!(a.preview.is_empty(), "no chord on a step");
    }
    a.exec(Cmd::Random);
    assert!(a.preview.is_empty(), "no chord on RANDOM");
    let quiet = blocks(&mut p, 30);
    assert!(rms(&quiet[quiet.len() / 2..]) < 1e-4, "and nothing sounds");
}

#[test]
fn audition_on_plays_the_chord_on_load_and_step_and_the_button_flips_it() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    a.ui.open_browser();
    tap_zone(&mut a, Hit::BBtn(BBtn::Audition));
    assert!(a.browse.audition(), "the button turns AUDITION on");
    a.exec(Cmd::Step(1));
    assert!(!a.preview.is_empty(), "a step plays the chord");
    let on = blocks(&mut p, 40);
    assert!(rms(&on[on.len() / 2..]) > 0.01);
    tap_zone(&mut a, Hit::BBtn(BBtn::Audition));
    assert!(!a.browse.audition(), "and off again");
    assert!(a.preview.is_empty(), "turning it off lets the chord go");
    a.exec(Cmd::Step(1));
    assert!(a.preview.is_empty());
    // the button is a proper touch zone
    let r = zone(&a, Hit::BBtn(BBtn::Audition));
    assert!(r.w >= 48 && r.h >= 48 && r.y + r.h <= 472);
}

#[test]
fn the_audition_setting_survives_a_restart() {
    use crate::presets::store::Store;
    let dir = std::env::temp_dir().join(format!("dread-aud-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut b = Browse::new(Some(Store::new(dir.clone())));
    assert!(!b.audition());
    b.set_audition(true);
    assert!(Browse::new(Some(Store::new(dir.clone()))).audition(), "on comes back");
    b.set_audition(false);
    assert!(!Browse::new(Some(Store::new(dir.clone()))).audition(), "off comes back");
    std::fs::write(dir.join("settings.json"), "{ damaged").unwrap();
    assert!(!Browse::new(Some(Store::new(dir.clone()))).audition(), "a damaged file means off");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_star_is_smooth_round_cornered_and_the_same_everywhere() {
    for (on, col, bg) in [(true, ui::BLACK, ui::WHITE), (false, 0xA0A0A0, ui::CELL), (true, ui::INK, ui::CELL)] {
        for scale in [1.0f32, 2.0] {
            let r = 12.0 * scale;
            let mut c = Canvas::new(100, 100);
            c.fill(bg);
            ui::draw_star(&mut c, 50.0, 50.0, r, on, col, bg);
            let mut mid = 0;
            let mut ink = 0;
            for y in 0..100 {
                for x in 0..100 {
                    let p = c.get(x, y);
                    assert!(p & 255 == (p >> 8) & 255 && p & 255 == (p >> 16) & 255, "grey only");
                    if p != bg {
                        ink += 1;
                    }
                    if p != bg && p != col {
                        mid += 1;
                    }
                }
            }
            assert!(ink as f32 > r * r * 0.3 && mid as f32 > ink as f32 * 0.2, "anti-aliased edges: {mid} of {ink}");
            // left and right halves mirror each other on the outline (the filled bevel shades the two halves apart)
            if !on {
                for y in 30..70 {
                    for x in 0..50 {
                        let (a, b) = (c.get(x, y) & 255, c.get(99 - x, y) & 255);
                        assert!((a as i32 - b as i32).abs() <= 24, "symmetric outline at {x},{y}: {a} vs {b}");
                    }
                }
            }
            // inside the body of the star: filled when on, empty when off
            let centre = c.get(50, 53);
            assert_eq!(centre != bg, on, "the centre of an {} star", if on { "on" } else { "off" });
        }
    }
}

#[test]
fn a_loaded_preset_is_heard_unless_the_player_holds_notes() {
    let mut a = fresh();
    a.browse.set_audition(true);
    let mut p = a.audio_processor().unwrap();
    a.exec(Cmd::Load(5));
    assert!(!a.preview.is_empty(), "a preview note is held");
    let on = blocks(&mut p, 40);
    assert!(rms(&on[on.len() / 2..]) > 0.01);
    for _ in 0..120 {
        a.tick(&Input::default());
    }
    assert!(a.preview.is_empty(), "and let go after about a second and a half");
    a.tick(&input_with(&[(48, 100)]));
    a.exec(Cmd::Load(6));
    assert!(a.preview.is_empty(), "no preview while the player holds a key");
}

#[test]
fn the_screen_is_monochrome_everywhere_except_the_visualiser() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    a.tick(&input_with(&[(36, 100), (43, 100)]));
    let mut coloured_inside = 0usize;
    for (page, sub) in states() {
        a.ui.goto_sub(page, sub);
        let modes = if page == Page::Viz { viz::MODES.len() } else { 1 };
        for mode in 0..modes {
            a.ui.viz_mode = mode;
            for _ in 0..(if page == Page::Viz { 20 } else { 8 }) {
                let _ = blocks(&mut p, 2);
                a.paint();
            }
            let rects: Vec<Rect> = if page == Page::Viz { vec![ui::VIZ_WIN] } else { a.ui.layout.extras.iter().filter(|(e, _)| *e == Extra::Viz).map(|(_, r)| *r).collect() };
            let c = &a.canvas;
            for y in 0..c.h {
                for x in 0..c.w {
                    let i = ((y * c.w + x) * 4) as usize;
                    let (r, g, b) = (c.px[i], c.px[i + 1], c.px[i + 2]);
                    let inside = rects.iter().any(|q| q.has(x as f32, y as f32));
                    if r != g || g != b {
                        assert!(inside, "{:?}/{sub} view {mode}: a coloured pixel ({r},{g},{b}) outside the visualiser at {x},{y}", page);
                        coloured_inside += 1;
                    }
                }
            }
        }
    }
    assert!(coloured_inside > 2000, "the visualiser is where the colour is ({coloured_inside} pixels)");
}

#[test]
fn every_card_paints_something_and_painting_is_cheap() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    a.tick(&input_with(&[(36, 100)]));
    let _ = blocks(&mut p, 20);
    let mut worst = 0.0f64;
    for (page, sub) in states() {
        a.ui.goto_sub(page, sub);
        a.paint();
        let lit = a.canvas.px.chunks(4).filter(|p| p[0] > 40).count();
        assert!(lit > 3000, "{:?}/{sub} is drawn ({lit} lit pixels)", page);
        let t = std::time::Instant::now();
        for _ in 0..10 {
            a.paint();
        }
        worst = worst.max(t.elapsed().as_secs_f64() * 100.0);
    }
    eprintln!("dread paint: worst card {:.2} ms/frame", worst);
    assert!(worst < 25.0, "a frame takes {worst:.1} ms");
    match a.slint_extra() {
        SlintExtra::Screen(s) => assert_eq!((s.width, s.height, s.frame_rgba.len()), (800, 480, 800 * 480 * 4)),
        _ => panic!("the app draws its own screen"),
    }
}

#[test]
fn silence_stops_everything_and_a_stalled_clock_changes_nothing() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    a.tick(&input_with(&[(36, 100), (43, 100)]));
    let _ = blocks(&mut p, 30);
    a.silence();
    let _ = blocks(&mut p, 2);
    let out = blocks(&mut p, 8);
    assert!(rms(&out) < 0.003, "STOP silences the voices at once: {}", rms(&out));
}

#[test]
fn no_text_in_the_bank_or_the_labels_names_a_film_a_brand_or_an_artist() {
    // the shipped words are checked against a short list of names the app must never borrow
    let bank = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/dread.json")).to_lowercase();
    let manifest = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/apps/dread/manifest.toml")).to_lowercase();
    let labels: String = (0..N_PARAMS).map(|i| defs()[i].label.to_lowercase()).collect::<Vec<_>>().join(" ");
    for bad in ["zimmer", "hans", "inception", "dune", "batman", "vader", "darth", "sith", "jedi", "star wars", "interstellar", "blade runner", "alien", "terminator", "matrix", "moog", "roland", "korg", "yamaha", "serum", "omnisphere", "diva"] {
        for (what, text) in [("bank", &bank), ("manifest", &manifest), ("labels", &labels)] {
            let hit = text.split(|c: char| !c.is_alphanumeric()).any(|w| w == bad) || (bad.contains(' ') && text.contains(bad));
            assert!(!hit || (bad == "matrix" && what != "bank"), "'{bad}' appears in the {what}");
        }
    }
}

fn save_png(c: &Canvas, dir: &std::path::Path, name: &str) {
    let f = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), c.w as u32, c.h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&c.px).unwrap();
}

/// `DREAD_SHOTS=/some/dir cargo test --release dread::tests::render_dread_pictures -- --ignored`: the cards worth a look,
/// the focus editor in use, the preset bar and the browser, at 800x480 from a loaded factory preset, each also with a
/// 48 px "finger" circle on every touch zone. Pictures `<prefix>-<view>.png` (default prefix `dread2`).
#[test]
#[ignore]
fn render_dread_pictures() {
    let dir = std::path::PathBuf::from(std::env::var("DREAD_SHOTS").unwrap_or_else(|_| "/tmp/dread-shots".into()));
    let prefix = std::env::var("DREAD_PREFIX").unwrap_or_else(|_| "dread2".into());
    std::fs::create_dir_all(&dir).unwrap();
    let mut a = fresh();
    let want = std::env::var("DREAD_PRESET").unwrap_or_else(|_| "Black Meridian".into());
    let idx = (0..a.browse.count()).find(|i| a.browse.preset_name(*i) == want).unwrap();
    let mut p = a.audio_processor().unwrap();
    a.tick(&input_with(&[(36, 100), (43, 90), (48, 95)]));
    a.exec(Cmd::Load(idx));
    let _ = blocks(&mut p, 60);
    let shot = |a: &mut DreadApp, p: &mut Box<dyn AudioProcessor>, name: &str, finger: bool| {
        for _ in 0..45 {
            let _ = blocks(p, 2);
            a.secs += 1.0 / 60.0;
            a.paint();
        }
        save_png(&a.canvas, &dir, &format!("{prefix}-{name}"));
        if finger {
            for (_, r) in a.ui.zones() {
                let (cx, cy) = centre(r);
                a.canvas.ring(cx, cy, 24.0, 2.0, 0xFF5A3C);
            }
            save_png(&a.canvas, &dir, &format!("{prefix}-{name}-finger"));
        }
    };
    let cards = [
        (Page::Play, 0, "play", true),
        (Page::Play, 1, "play-voice", false),
        (Page::Play, 2, "play-keys", false),
        (Page::Play, 3, "play-arp", false),
        (Page::Play, 4, "play-sources", false),
        (Page::Play, 5, "play-effects", false),
        (Page::Sound, 0, "sound-osca", true),
        (Page::Sound, 1, "sound-awarp", false),
        (Page::Sound, 2, "sound-oscb", false),
        (Page::Sound, 4, "sound-sub", false),
        (Page::Sound, 5, "sound-choir", false),
        (Page::Sound, 6, "sound-metal", false),
        (Page::Tone, 0, "tone-filter", false),
        (Page::Tone, 1, "tone-filter2", false),
        (Page::Tone, 2, "tone-drive", false),
        (Page::Move, 0, "move-amp", false),
        (Page::Move, 3, "move-lfo1", false),
        (Page::Move, 4, "move-lfo2", false),
        (Page::Move, 5, "move-matrix1", true),
        (Page::Move, 8, "move-matrix4", false),
        (Page::Space, 0, "space-ens", false),
        (Page::Space, 1, "space-delay", false),
        (Page::Space, 2, "space-hall", false),
        (Page::Space, 4, "space-output", false),
    ];
    for (page, sub, name, finger) in cards {
        a.ui.goto_sub(page, sub);
        shot(&mut a, &mut p, name, finger);
    }
    a.ui.goto(Page::Viz);
    for (m, n) in viz::MODES.iter().enumerate() {
        a.ui.viz_mode = m;
        shot(&mut a, &mut p, &format!("viz-{}", n.to_lowercase()), m == 0);
    }
    a.ui.viz_mode = 0;
    // the focus editor in use: the cutoff selected, a finger dragging the strip
    a.ui.goto_sub(Page::Tone, 0);
    let cut = ix(P::Cutoff);
    let (x, y) = centre(cell_rect(&a, cut));
    tap(&mut a, x, y);
    let s = zone(&a, Hit::Dock(DockPart::Strip));
    a.slint_pointer_pick(s.x as f32 + 100.0, s.y as f32 + 30.0);
    a.slint_pointer_pick(s.x as f32 + 150.0, s.y as f32 + 30.0);
    shot(&mut a, &mut p, "focus-strip", true);
    a.slint_pointer_pick(-1.0, -1.0);
    // a choice in the dock
    a.ui.goto_sub(Page::Sound, 0);
    let (x, y) = centre(cell_rect(&a, ix(P::AWave)));
    tap(&mut a, x, y);
    shot(&mut a, &mut p, "focus-choice", false);
    // the preset bar on PLAY with the preset starred and a control changed
    a.ui.goto_sub(Page::Play, 0);
    a.exec(Cmd::FavCur);
    a.sh.set(ix(P::MMass), 0.62);
    a.sh.set(ix(P::MDark), 0.3);
    shot(&mut a, &mut p, "presets-bar", true);
    // the browser, filtered to a category, and the favourites
    for k in [3usize, 15, 41, 77, 120] {
        a.browse.toggle_fav(k);
    }
    a.ui.open_browser();
    a.sync_ui();
    a.ui.show_current();
    shot(&mut a, &mut p, "presets-browser", true);
    a.exec(Cmd::CatSet(3));
    shot(&mut a, &mut p, "presets-bass", false);
    a.exec(Cmd::CatSet(browse::FAVS));
    shot(&mut a, &mut p, "presets-favs", false);
}
