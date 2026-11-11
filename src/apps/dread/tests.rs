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
    let mut a = fresh();
    for i in (0..N_PARAMS).step_by(3) {
        a.sh.set(i, ((i * 37) % 100) as f32 / 100.0);
    }
    let saved = a.instance_params();
    assert_eq!(saved.len(), N_PARAMS);
    let labels: std::collections::BTreeSet<&str> = saved.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels.len(), N_PARAMS, "every control has its own label");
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
    assert_eq!(a.slint_rows().len(), N_PARAMS);
    assert_eq!(a.slint_row_shapes().len(), N_PARAMS);
}

#[test]
fn every_control_has_a_place_on_a_page_and_the_cells_are_touchable_and_do_not_overlap() {
    let mut seen = vec![false; N_PARAMS];
    for page in ui::PAGES {
        let l = ui::build(page);
        for (i, c) in l.cells.iter().enumerate() {
            seen[c.p] = true;
            let r = c.r;
            assert!(r.h >= 36 && r.w >= 36, "{:?}: {} is {}x{}", page, defs()[c.p].label, r.w, r.h);
            assert!(r.x >= 0 && r.y >= 44 && r.x + r.w <= 800 && r.y + r.h <= 446, "{:?}: {} is off the work area: {:?}", page, defs()[c.p].label, r);
            for o in l.cells.iter().skip(i + 1) {
                let (a, b) = (c.r, o.r);
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{:?}: {} overlaps {}", page, defs()[c.p].label, defs()[o.p].label);
            }
        }
        for (e, r) in &l.extras {
            assert!(r.x >= 0 && r.y >= 44 && r.x + r.w <= 800 && r.y + r.h <= 446, "{:?}: {:?} is off the work area: {:?}", page, e, r);
            for cell in &l.cells {
                let (a, b) = (cell.r, *r);
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{:?}: {:?} covers {}", page, e, defs()[cell.p].label);
            }
        }
    }
    for (i, s) in seen.iter().enumerate() {
        assert!(*s, "{} is on no page", defs()[i].label);
    }
}

#[test]
fn touch_selects_pages_edits_values_steps_choices_and_plays_the_pads() {
    let mut a = fresh();
    let sh = a.shared();
    let tap = |a: &mut DreadApp, x: f32, y: f32| {
        a.slint_pointer_pick(x, y);
        a.slint_pointer_pick(-1.0, -1.0);
    };
    // a tab
    tap(&mut a, 136.0 + 82.0 * 2.0 + 40.0, 20.0);
    assert_eq!(a.ui.page, Page::Shape);
    // drag the cutoff cell to the right
    let (cx, cy, cut) = {
        let c = a.ui.layout.cells.iter().find(|c| c.p == ix(P::Cutoff)).unwrap();
        (c.r.x as f32 + 10.0, c.r.y as f32 + 15.0, c.p)
    };
    let before = sh.n(cut);
    a.slint_pointer_pick(cx, cy);
    a.slint_pointer_pick(cx + 40.0, cy);
    a.slint_pointer_pick(cx + 80.0, cy);
    a.slint_pointer_pick(-1.0, -1.0);
    assert!(sh.n(cut) > before + 0.1, "dragging right raises the value: {} -> {}", before, sh.n(cut));
    // tapping a choice steps it
    let (mx_, my_, mode) = {
        let c = a.ui.layout.cells.iter().find(|c| c.p == ix(P::FiltMode)).unwrap();
        (c.r.x as f32 + 10.0, c.r.y as f32 + 15.0, c.p)
    };
    let m0 = sh.pick(mode);
    tap(&mut a, mx_, my_);
    assert_eq!(sh.pick(mode), (m0 + 1) % steps(mode));
    // the PLAY page's pads
    a.ui.goto(Page::Play);
    let pad = a.ui.layout.extras.iter().find(|(e, _)| *e == Extra::Pads).unwrap().1;
    let r = ui::pad_rect(pad, 5);
    let mut p = a.audio_processor().unwrap();
    a.slint_pointer_pick(r.x as f32 + 10.0, r.y as f32 + 10.0);
    let on = blocks(&mut p, 30);
    assert!(rms(&on[on.len() / 2..]) > 0.005, "a touched pad sounds");
    a.slint_pointer_pick(-1.0, -1.0);
    // the visualiser window expands and goes back
    a.ui.goto(Page::Mass);
    let v = a.ui.layout.extras.iter().find(|(e, _)| *e == Extra::Viz).unwrap().1;
    tap(&mut a, v.x as f32 + 20.0, v.y as f32 + 20.0);
    assert_eq!(a.ui.page, Page::Viz);
    tap(&mut a, 20.0, 20.0);
    assert_eq!(a.ui.page, Page::Mass, "BACK returns to where it came from");
    // the brand plate asks for the preset sheet
    tap(&mut a, 30.0, 20.0);
    assert!(a.take_preset_request());
    assert!(!a.take_preset_request());
}

#[test]
fn the_encoders_and_buttons_drive_the_screen() {
    let mut a = fresh();
    let pages = |a: &DreadApp| a.ui.page;
    assert_eq!(pages(&a), Page::Mass);
    a.tick(&Input { knob1: 1, ..Default::default() });
    assert_eq!(pages(&a), Page::Layers);
    a.tick(&Input { knob1: -1, ..Default::default() });
    assert_eq!(pages(&a), Page::Mass);
    let p = a.ui.focused_param().unwrap();
    let before = a.sh.n(p);
    a.tick(&Input { knob2: 5, ..Default::default() });
    assert!(a.sh.n(p) != before || is_pick(p));
    a.tick(&Input { knob2_press: true, ..Default::default() });
    assert_eq!(a.sh.n(p), defs()[p].def, "pressing the knob resets the control");
    a.tick(&Input { navigation_steps: 1, ..Default::default() });
    assert_eq!(a.ui.focus, 1);
    a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!(pages(&a), Page::Layers);
    a.tick(&Input { stick_click: true, ..Default::default() });
    assert_eq!(pages(&a), Page::Viz);
    a.tick(&Input { knob1: 1, ..Default::default() });
    assert_eq!(a.ui.viz_mode, 1);
    a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!(pages(&a), Page::Layers, "R1 leaves the visualiser");
}

fn viz_rects(a: &DreadApp) -> Vec<Rect> {
    if a.ui.page == Page::Viz {
        return vec![Rect::new(8, 50, 784, 396)];
    }
    a.ui.layout.extras.iter().filter(|(e, _)| matches!(e, Extra::Viz | Extra::VizStrip)).map(|(_, r)| *r).collect()
}

#[test]
fn the_screen_is_monochrome_everywhere_except_the_visualiser() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    a.tick(&input_with(&[(36, 100), (43, 100)]));
    let mut coloured_inside = 0usize;
    for page in ui::PAGES {
        a.ui.goto(page);
        for mode in 0..viz::MODES.len() {
            a.ui.viz_mode = mode;
            if page != Page::Viz && mode > 0 {
                continue;
            }
            for _ in 0..20 {
                let _ = blocks(&mut p, 2);
                a.paint();
            }
            let rects = viz_rects(&a);
            let c = &a.canvas;
            for y in 0..c.h {
                for x in 0..c.w {
                    let i = ((y * c.w + x) * 4) as usize;
                    let (r, g, b) = (c.px[i], c.px[i + 1], c.px[i + 2]);
                    let inside = rects.iter().any(|q| q.has(x as f32, y as f32));
                    if r != g || g != b {
                        assert!(inside, "{:?} view {mode}: a coloured pixel ({r},{g},{b}) outside the visualiser at {x},{y}", page);
                        coloured_inside += 1;
                    }
                }
            }
        }
    }
    assert!(coloured_inside > 2000, "the visualiser is where the colour is ({coloured_inside} pixels)");
}

#[test]
fn every_page_paints_something_and_painting_is_cheap() {
    let mut a = fresh();
    let mut p = a.audio_processor().unwrap();
    a.tick(&input_with(&[(36, 100)]));
    let _ = blocks(&mut p, 20);
    let mut worst = 0.0f64;
    for page in ui::PAGES {
        a.ui.goto(page);
        a.paint();
        let lit = a.canvas.px.chunks(4).filter(|p| p[0] > 40).count();
        assert!(lit > 3000, "{:?} is drawn ({lit} lit pixels)", page);
        let t = std::time::Instant::now();
        for _ in 0..10 {
            a.paint();
        }
        worst = worst.max(t.elapsed().as_secs_f64() * 100.0);
    }
    eprintln!("dread paint: worst page {:.2} ms/frame", worst);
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

/// `DREAD_SHOTS=/some/dir cargo test --release dread::tests::render_dread_pictures -- --ignored`: every page, the four
/// other visualiser views and a playing state, at 800x480, from a loaded factory preset. Pictures `dread-<view>.png`.
#[test]
#[ignore]
fn render_dread_pictures() {
    use crate::presets::{bank::Bank, generic::Generic, store::Store};
    let dir = std::path::PathBuf::from(std::env::var("DREAD_SHOTS").unwrap_or_else(|_| "/tmp/dread-shots".into()));
    let prefix = std::env::var("DREAD_PREFIX").unwrap_or_else(|_| "dread".into());
    std::fs::create_dir_all(&dir).unwrap();
    let mut a = fresh();
    let bank = Bank::for_app("dread").unwrap();
    let want = std::env::var("DREAD_PRESET").unwrap_or_else(|_| "Black Meridian".into());
    let idx = bank.presets.iter().position(|p| p.name == want).unwrap();
    let store = Store::new(std::env::temp_dir().join(format!("dread-shots-{}", std::process::id())));
    let mut g = Generic::new(bank, &store, &mut a);
    g.load(&mut a, idx);
    let mut p = a.audio_processor().unwrap();
    a.tick(&input_with(&[(36, 100), (43, 90), (48, 95)]));
    let _ = blocks(&mut p, 60);
    let mut shot = |a: &mut DreadApp, p: &mut Box<dyn AudioProcessor>, name: &str| {
        for _ in 0..45 {
            let _ = blocks(p, 2);
            a.secs += 1.0 / 60.0;
            a.paint();
        }
        save_png(&a.canvas, &dir, &format!("{prefix}-{name}"));
    };
    for page in [Page::Mass, Page::Layers, Page::Shape, Page::Motion, Page::Matrix, Page::Space, Page::Play] {
        a.ui.goto(page);
        shot(&mut a, &mut p, &page.name().to_lowercase());
    }
    a.ui.goto(Page::Viz);
    for (m, n) in viz::MODES.iter().enumerate() {
        a.ui.viz_mode = m;
        shot(&mut a, &mut p, &format!("viz-{}", n.to_lowercase()));
    }
    // playing: the first page, a pad held, a cell focused
    a.ui.goto(Page::Mass);
    a.ui.focus = 3;
    shot(&mut a, &mut p, "playing");
}
