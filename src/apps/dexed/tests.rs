//! Dexed's tests: the sound (through the real engine), every control path through the real touch map, the bank
//! files, SysEx in and out, compare and store, the macros, and the first minute.

use super::ui::{Act, Kb, Kind, Tgt, Wd, S_ALG, S_DETUNE, S_ENV, S_HOME, S_LEVEL, S_PEG, S_PERFORM, S_RATIO, S_VOICE, S_VOICES, SPEC};
use super::*;

// ---------------------------------------------------------------------------------------------------- helpers

fn tmp() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("portamax-dexed-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A voice with one audible carrier: operator 1 at `level`, the rest silent, in `algorithm` (0 to 31).
fn sine_voice(algorithm: i32, level: i32, name: &str) -> Dx7Voice {
    let mut v = Dx7Voice::init();
    v.set(Field::G(GlobF::Algorithm), algorithm);
    v.set(Field::Op(0, OpF::Out), level);
    v.set_name(name);
    v
}

fn presets_with(files: &[(&str, Vec<u8>)]) -> PathBuf {
    let dir = tmp();
    for (path, data) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    }
    dir
}

fn new_app(presets: &Path, saves: &Path) -> DexedApp {
    DexedApp::with_dirs(presets, saves, Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
}

fn app(presets: &Path) -> DexedApp {
    new_app(presets, &tmp())
}

fn real_app() -> DexedApp {
    new_app(Path::new(DX7_PRESETS_DIR), &tmp())
}

fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
    let mut all = Vec::new();
    for _ in 0..blocks {
        let mut buf = vec![0.0f32; 512 * 2];
        p.process(&mut buf, 2, 48_000.0);
        assert!(buf.iter().all(|v| v.is_finite()));
        all.extend(buf.iter().step_by(2));
    }
    all
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn hz(x: &[f32]) -> f32 {
    let crossings = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    crossings as f32 / (x.len() as f32 / 48_000.0)
}

fn key(a: &mut DexedApp, note: usize, down: bool) {
    let mut input = Input::default();
    input.midi_keys.0[note] = if down { 100 } else { 0 };
    a.tick(&input);
}


fn tap(a: &mut DexedApp, x: f32, y: f32) {
    a.pointer(x, y);
    a.pointer(-1.0, -1.0);
}

/// A tap on one of the four steppers in HOME's header (they are drawn by the header, not widgets of their own).
fn tap_hdr(a: &mut DexedApp, act: Act) {
    on_screen(a, S_HOME);
    let (r, _) = ui::home_header_buttons().into_iter().find(|(_, x)| *x == act).unwrap();
    let (x, y) = r.center();
    tap(a, x, y);
}

fn tap_act(a: &mut DexedApp, act: Act) {
    let w = a.widgets().into_iter().find(|w| w.act == Some(act)).unwrap_or_else(|| panic!("no widget does {act:?} (screen {})", a.at));
    let (x, y) = w.r.center();
    tap(a, x, y);
}

/// Shows a screen; the bank sheet and the keyboard are closed.
fn on_screen(a: &mut DexedApp, s: usize) {
    a.ui.sheet = false;
    a.ui.kb = None;
    a.at = s;
}

/// The bank sheet, open on the VOICES screen.
fn on_sheet(a: &mut DexedApp) {
    on_screen(a, S_VOICES);
    a.act(Act::OpenSheet);
    a.focus = None;
}

#[test]
fn a_bulk_dump_gives_32_named_voices_in_a_named_bank() {
    let dir = presets_with(&[("My Bank/bank.syx", bulk_dump(&[sine_voice(31, 99, "SINE ONE")]))]);
    let a = app(&dir);
    assert_eq!(a.banks.len(), 2, "the folder's bank and My Voices");
    assert_eq!(a.banks[0].name, "My Bank");
    assert_eq!(a.banks[0].voices.len(), 32);
    assert_eq!(a.banks[0].voices[0].name(), "SINE ONE");
    assert!(a.banks[1].user && a.banks[1].voices.is_empty());
    assert_eq!(a.voice_name(), "SINE ONE");
}

#[test]
fn a_key_plays_a_real_dx7_voice_at_its_pitch_and_releases() {
    let dir = presets_with(&[("bank.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    assert!(rms(&render(&mut p, 5)) < 1e-6, "silent before a note");
    key(&mut a, 69, true);
    render(&mut p, 4);
    let out = render(&mut p, 40);
    assert!(rms(&out) > 0.02, "a key sounds ({})", rms(&out));
    let f = hz(&out);
    assert!((f - 440.0).abs() < 6.0, "A4 plays at 440 Hz, got {f}");
    key(&mut a, 69, false);
    render(&mut p, 120);
    assert!(rms(&render(&mut p, 10)) < 0.005, "the envelope releases");
}

#[test]
fn with_no_banks_it_plays_the_dx7s_power_on_voice() {
    let dir = tmp();
    let mut a = app(&dir);
    assert_eq!(a.banks.len(), 1, "only My Voices");
    assert_eq!(a.voice_name(), "INIT VOICE");
    let mut p = a.audio_processor().unwrap();
    key(&mut a, 60, true);
    render(&mut p, 4);
    let out = render(&mut p, 30);
    assert!(rms(&out) > 0.02, "INIT VOICE is audible ({})", rms(&out));
    assert!((hz(&out) - 261.6).abs() < 5.0, "middle C, got {}", hz(&out));
}

#[test]
fn a_chord_never_clips_and_a_single_note_is_untouched() {
    let dir = presets_with(&[("bank.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let peak = |keys: &[usize], level: f32| {
        let mut a = app(&dir);
        a.p.level.set(level);
        let mut p = a.audio_processor().unwrap();
        let mut input = Input::default();
        for k in keys {
            input.midi_keys.0[*k] = 127;
        }
        a.tick(&input);
        render(&mut p, 60).iter().fold(0.0f32, |m, v| m.max(v.abs()))
    };
    assert!(peak(&[69], 0.8) < 0.6, "one note stays under the knee");
    let many: Vec<usize> = (0..12).map(|k| 48 + k * 3).collect();
    assert!(peak(&many, 1.0) <= 1.0, "twelve notes at full level never exceed full scale");
    assert!((soft_limit(0.3) - 0.3).abs() < 1e-6 && soft_limit(5.0) <= 1.0 && soft_limit(-5.0) >= -1.0);
}

#[test]
fn a_level_change_does_not_click() {
    let dir = presets_with(&[("bank.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    key(&mut a, 69, true);
    render(&mut p, 20);
    a.p.level.set(0.3);
    let out = render(&mut p, 4);
    let worst = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.03, "largest step across the level change: {worst}");
}

#[test]
fn browsing_changes_the_voice_that_sounds() {
    let mut voices = vec![sine_voice(31, 20, "QUIET"), sine_voice(31, 99, "LOUD")];
    voices.resize(32, sine_voice(31, 99, "LOUD"));
    let dir = presets_with(&[("b.syx", bulk_dump(&voices))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    key(&mut a, 60, true);
    render(&mut p, 4);
    let first = rms(&render(&mut p, 30));
    a.kit_edit(C_VOICE, 1);
    assert_eq!(a.voice_name(), "LOUD");
    render(&mut p, 1);
    key(&mut a, 60, false);
    key(&mut a, 60, true);
    render(&mut p, 4);
    let second = rms(&render(&mut p, 30));
    assert!(second > first * 3.0, "a louder voice is louder: {first} -> {second}");
    a.kit_edit(C_VOICE, -1);
    a.kit_edit(C_VOICE, -1);
    assert_eq!(a.voice, 31, "wraps backwards");
}

#[test]
fn all_32_algorithms_make_sound_and_stay_bounded() {
    for alg in 0..32 {
        let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(alg, 99, "ALG")]))]);
        let mut a = app(&dir);
        let mut p = a.audio_processor().unwrap();
        key(&mut a, 60, true);
        render(&mut p, 2);
        let out = render(&mut p, 20);
        assert!(rms(&out) > 0.005 && out.iter().all(|v| v.abs() <= 2.0), "algorithm {}: {}", alg + 1, rms(&out));
    }
}

#[test]
fn bend_moves_the_pitch_by_the_wheel_range() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    key(&mut a, 69, true);
    render(&mut p, 6);
    let base = hz(&render(&mut p, 40));
    a.kit_set_norm(C_BEND, 1.0);
    render(&mut p, 4);
    let bent = hz(&render(&mut p, 40));
    assert!((bent / base - 1.1225).abs() < 0.02, "a full bend is two semitones up ({base} -> {bent})");
}

#[test]
fn the_real_syx_in_the_repo_loads_and_every_voice_plays() {
    let banks = scan_banks(Path::new(DX7_PRESETS_DIR));
    if banks.is_empty() {
        return;
    }
    let mut a = real_app();
    let mut p = a.audio_processor().unwrap();
    for v in 0..a.voices_in_bank() {
        a.load_at(a.bank, v);
        let mut input = Input::default();
        input.midi_keys.0[57] = 100;
        input.midi_keys.0[64] = 100;
        a.tick(&input);
        render(&mut p, 2);
        let out = render(&mut p, 12);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "voice {} ({}) is finite and never clips", v + 1, a.voice_name());
        a.tick(&Input::default());
        render(&mut p, 2);
    }
}

#[test]
fn its_controls_are_mod_inputs() {
    let modbus = Arc::new(ModBus::new());
    let a = DexedApp::with_dirs(&tmp(), &tmp(), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::clone(&modbus), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    for name in ["Dexed: Level", "Dexed: Bend", "Dexed: Mod", "Dexed: Pressure", "Mixer: Dexed Level"] {
        assert!(modbus.index_of(name).is_some(), "{name}");
    }
    assert!(a.play_column().is_some());
}

/// V/Oct, Trig and Level are real: they move the pitch, play the last key as a held note, and close the voice.
#[test]
fn the_module_jacks_move_pitch_gate_the_voice_and_shape_its_level() {
    let dir = presets_with(&[("bank.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let mk = || {
        let modbus = Arc::new(ModBus::new());
        let a = DexedApp::with_dirs(&dir, &tmp(), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::clone(&modbus), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
        (a, modbus)
    };
    let (mut a, _) = mk();
    let mut p = a.audio_processor().unwrap();
    key(&mut a, 60, true);
    render(&mut p, 20);
    let base = render(&mut p, 10);
    let (base_rms, base_hz) = (rms(&base), hz(&base));
    assert!(base_rms > 0.01 && (base_hz - 261.6).abs() < 6.0, "{base_rms} {base_hz}");
    let (mut a, bus) = mk();
    let mut p = a.audio_processor().unwrap();
    bus.cv_write("Dexed: Level", 0.0);
    key(&mut a, 60, true);
    render(&mut p, 20);
    assert!(rms(&render(&mut p, 10)) < base_rms * 0.02, "Level 0 closes it");
    let (mut a, bus) = mk();
    let mut p = a.audio_processor().unwrap();
    bus.cv_write("Dexed: V/Oct", 0.2);
    key(&mut a, 60, true);
    render(&mut p, 20);
    let up = hz(&render(&mut p, 10));
    assert!((up / base_hz - 2.0).abs() < 0.08, "{base_hz} Hz -> {up} Hz");
    let (mut a, bus) = mk();
    let mut p = a.audio_processor().unwrap();
    assert!(rms(&render(&mut p, 10)) < 1e-4);
    bus.cv_write("Dexed: Trig", 1.0);
    render(&mut p, 20);
    let held = render(&mut p, 10);
    assert!(rms(&held) > 0.01 && (hz(&held) - base_hz).abs() < 6.0, "a gate plays middle C");
    bus.cv_write("Dexed: Trig", 0.0);
    render(&mut p, 80);
    assert!(rms(&render(&mut p, 10)) < base_rms * 0.05, "and falling ends it");
}

// ---------------------------------------------------------------------------------------------------- touch: every control path

// ---------------------------------------------------------------------------------------------------- touch: every control path

/// The six-column screens' pages and the other screens that hold a pipe: (screen, pages).
const PIPE_SCREENS: [(usize, usize); 6] = [(S_LEVEL, 4), (S_RATIO, 3), (S_DETUNE, 1), (S_ENV, 2), (S_VOICE, 1), (S_PERFORM, 2)];

/// The pipe that sets `t`, looking through every page of every screen and every operator.
fn find_col(a: &mut DexedApp, t: Tgt) -> Option<Wd> {
    for (screen, pages) in PIPE_SCREENS {
        for page in 0..pages {
            for sel in 0..6 {
                a.ui.page[screen] = page;
                a.ui.sel = sel;
                a.ui.sheet = false;
                if let Some(w) = a.widgets().into_iter().find(|w| matches!(&w.kind, Kind::Col(c) if c.tgt == t && !matches!(w.act, Some(Act::OpOn(_))))) {
                    return Some(w);
                }
            }
        }
    }
    None
}

fn drag_col(a: &mut DexedApp, w: &Wd, from_y: f32, to_y: f32) {
    let x = w.r.center().0;
    // a finger above the window (y < 0) is a lift: start low enough that the whole drag stays on the glass
    let d = to_y - from_y;
    let (from_y, to_y) = if d < 0.0 { let f = from_y.max(10.0 - d).min(360.0); (f, f + d) } else { (from_y, to_y) };
    a.pointer(x, from_y);
    a.pointer(x, to_y);
    a.pointer(-1.0, -1.0);
}

#[test]
fn every_parameter_has_a_pipe_and_one_drag_sets_it_edge_to_edge() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(0, 99, "T")]))]);
    let mut a = app(&dir);
    let mut missing = Vec::new();
    let mut n = 0;
    for f in Field::all() {
        let by_other = matches!(f, Field::G(GlobF::Algorithm) | Field::G(GlobF::PegRate(_)) | Field::G(GlobF::PegLevel(_)) | Field::Op(_, OpF::Rate(_)) | Field::Op(_, OpF::Level(_)));
        if by_other {
            continue;
        }
        let Some(w) = find_col(&mut a, Tgt::F(f)) else {
            // the two sync switches are buttons of the VOICE screen
            on_screen(&mut a, S_VOICE);
            match a.widgets().into_iter().find(|w| w.act == Some(Act::Flip(Tgt::F(f)))) {
                Some(b) => {
                    n += 1;
                    let before = a.edit.get(f);
                    tap(&mut a, b.r.center().0, b.r.center().1);
                    assert_ne!(a.edit.get(f), before, "{f:?}: a tap flips the switch");
                    tap(&mut a, b.r.center().0, b.r.center().1);
                    assert_eq!(a.edit.get(f), before);
                }
                None => missing.push(f),
            }
            continue;
        };
        n += 1;
        let Kind::Col(c) = &w.kind else { unreachable!() };
        let before = a.edit.get(f);
        if c.sw {
            tap(&mut a, w.r.center().0, 200.0);
            assert_eq!(a.edit.get(f), 1 - before.min(1), "{f:?}: a tap flips a switch");
            tap(&mut a, w.r.center().0, 200.0);
            assert_eq!(a.edit.get(f), before.min(1), "{f:?}: and back");
        } else {
            drag_col(&mut a, &w, 200.0, 200.0 - 260.0);
            assert_eq!(a.edit.get(f), f.max(), "{f:?}: a full drag up reaches the top");
            drag_col(&mut a, &w, 200.0, 200.0 + 260.0);
            assert_eq!(a.edit.get(f), 0, "{f:?}: and the bottom");
        }
    }
    assert!(missing.is_empty(), "no pipe for {missing:?}");
    assert_eq!(n, 6 * 13 + 10, "every operator parameter outside the envelopes (6 x 13) and the ten voice ones");
}

#[test]
fn a_drag_is_relative_to_where_the_finger_came_down_and_a_tap_changes_nothing() {
    let mut a = app(&tmp());
    a.edit_field(Field::Op(0, OpF::Out), 50);
    a.ui.page[S_LEVEL] = 0;
    let w = find_col(&mut a, Tgt::F(Field::Op(0, OpF::Out))).unwrap();
    tap(&mut a, w.r.center().0, 100.0);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 50, "a tap does not move a pipe");
    // half a pipe up is half the range
    drag_col(&mut a, &w, 300.0, 300.0 - ui::CH as f32 / 2.0);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 99, "50 + 50 clamps at the top");
    a.edit_field(Field::Op(0, OpF::Out), 20);
    drag_col(&mut a, &w, 300.0, 300.0 - ui::CH as f32 * 0.4);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 60, "20 + 0.4 of 99");
    // the pipe that was touched is the lit one, and its operator the selected one
    assert_eq!(a.ui.lit, Tgt::F(Field::Op(0, OpF::Out)));
}

#[test]
fn the_algorithm_cards_set_the_algorithm_and_the_header_wiring_follows_it() {
    let mut a = real_app();
    on_screen(&mut a, S_ALG);
    for i in 0..32 {
        tap_act(&mut a, Act::AlgPick(i));
        assert_eq!(a.edit.algorithm(), i);
        assert_eq!(a.sounding_voice().algorithm(), i, "the engine gets it");
        // the header's wiring is the same algorithm: a tap on operator k selects it
        let area = ui::header_wire_area();
        let cs = ui::draw_alg_centres(i, area, ui::HDR_NODE);
        for op in 0..6 {
            tap(&mut a, cs[op].0, cs[op].1);
            assert_eq!(a.ui.sel, op, "alg {i}: a tap on node {op} selects it");
        }
    }
    // a tap beside the nodes goes to the ALGORITHM screen
    a.focus = None;
    tap(&mut a, 650.0, 62.0);
    assert_eq!(a.focus_panel(), Some(S_ALG));
}

/// The wiring of all 32 algorithms as the reference mock tabulated it (operators 0..5 = OP1..OP6, edges
/// [modulator, target], and the feedback operator). The real table is the engine's (`fm_core.cc`, decoded in `algo.rs`).
const MOCK_ALG: [(&[(usize, usize)], usize); 32] = [
    (&[(5, 4), (4, 3), (3, 2), (1, 0)], 5),
    (&[(5, 4), (4, 3), (3, 2), (1, 0)], 1),
    (&[(5, 4), (4, 3), (2, 1), (1, 0)], 5),
    (&[(5, 4), (4, 3), (2, 1), (1, 0)], 3), // the mock put the feedback on OP6; the engine loops OP4 back to OP6
    (&[(5, 4), (3, 2), (1, 0)], 5),
    (&[(5, 4), (3, 2), (1, 0)], 4), // likewise: the engine's feedback is OP5 (loops to OP6)
    (&[(5, 4), (4, 2), (3, 2), (1, 0)], 5),
    (&[(5, 4), (4, 2), (3, 2), (1, 0)], 3),
    (&[(5, 4), (4, 2), (3, 2), (1, 0)], 1),
    (&[(5, 3), (4, 3), (2, 1), (1, 0)], 2),
    (&[(5, 3), (4, 3), (2, 1), (1, 0)], 5),
    (&[(5, 2), (4, 2), (3, 2), (1, 0)], 1),
    (&[(5, 2), (4, 2), (3, 2), (1, 0)], 5),
    (&[(5, 3), (4, 3), (3, 2), (1, 0)], 5),
    (&[(5, 3), (4, 3), (3, 2), (1, 0)], 1),
    (&[(5, 4), (3, 2), (4, 0), (2, 0), (1, 0)], 5),
    (&[(5, 4), (3, 2), (4, 0), (2, 0), (1, 0)], 1),
    (&[(5, 4), (4, 3), (3, 0), (2, 0), (1, 0)], 2),
    (&[(5, 4), (5, 3), (2, 1), (1, 0)], 5),
    (&[(5, 3), (4, 3), (2, 1), (2, 0)], 2),
    (&[(5, 4), (5, 3), (2, 1), (2, 0)], 2),
    (&[(5, 4), (5, 3), (5, 2), (1, 0)], 5),
    (&[(5, 4), (5, 3), (2, 1)], 5),
    (&[(5, 4), (5, 3), (5, 2)], 5),
    (&[(5, 4), (5, 3)], 5),
    (&[(5, 3), (4, 3), (2, 1)], 5),
    (&[(5, 3), (4, 3), (2, 1)], 2),
    (&[(4, 3), (3, 2), (1, 0)], 4),
    (&[(5, 4), (3, 2)], 5),
    (&[(4, 3), (3, 2)], 4),
    (&[(5, 4)], 5),
    (&[], 5),
];

#[test]
fn the_32_wirings_come_from_the_engines_table_and_agree_with_the_reference_mock() {
    let src = include_str!("../../../vendor/dexed/msfa/fm_core.cc");
    assert!(src.contains("0xc1, 0x11, 0x11, 0x14, 0x01, 0x14"), "the table in algo.rs is the engine's first row");
    let mut differ = Vec::new();
    for i in 0..32 {
        let real = &algo::all()[i];
        let (edges, fb) = MOCK_ALG[i];
        let mut mine: Vec<(usize, usize)> = (0..6).flat_map(|m| real.targets(m).map(move |t| (m, t))).collect();
        let mut theirs: Vec<(usize, usize)> = edges.to_vec();
        mine.sort();
        theirs.sort();
        if mine != theirs || real.fb_from != fb {
            differ.push((i + 1, mine, real.fb_from, theirs, fb));
        }
        // every algorithm has at least one carrier and nothing feeds a carrier from nowhere
        assert!(real.n_carriers() >= 1);
    }
    assert!(differ.is_empty(), "the mock's table and the engine's disagree on: {differ:?}");
}

#[test]
fn every_algorithm_card_is_drawn_differently_and_marks_carriers_and_feedback() {
    let mut a = real_app();
    let mut seen = std::collections::HashSet::new();
    let p = ui::pal(false);
    for i in 0..32 {
        let mut c = crate::apps::pedalboard::canvas::Canvas::new(120, 80);
        c.fill(p.paper);
        ui::draw_alg(&mut c, &p, i, ui::Rect::new(8, 8, 104, 64), 12, true, None, &[true; 6]);
        let reds = c.px.chunks_exact(4).filter(|q| (q[0] as u32) << 16 | (q[1] as u32) << 8 | q[2] as u32 == p.red).count();
        let blues = c.px.chunks_exact(4).filter(|q| (q[0] as u32) << 16 | (q[1] as u32) << 8 | q[2] as u32 == p.blue).count();
        let n_car = algo::all()[i].n_carriers();
        assert!(reds >= n_car * 40, "alg {}: {n_car} red carriers drawn ({reds} px)", i + 1);
        assert_eq!(blues > 0, n_car < 6, "alg {}: modulators are blue unless all six are carriers", i + 1);
        seen.insert(c.px.clone());
    }
    assert!(seen.len() >= 28, "the cards are 32 different pictures (they repeat only where the wiring does): {}", seen.len());
    on_screen(&mut a, S_ALG);
    assert_eq!(a.widgets().iter().filter(|w| matches!(w.kind, Kind::Card { .. })).count(), 32);
}

#[test]
fn an_operator_switch_silences_that_operator_in_the_engine() {
    // algorithm 32: all six are carriers, so each is heard on its own
    let mut v = Dx7Voice::init();
    v.set(Field::G(GlobF::Algorithm), 31);
    for op in 0..6u8 {
        v.set(Field::Op(op, OpF::Out), 70);
        v.set(Field::Op(op, OpF::Coarse), 1 + op as i32);
    }
    let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    key(&mut a, 48, true);
    render(&mut p, 8);
    let all = rms(&render(&mut p, 10));
    on_screen(&mut a, S_LEVEL);
    a.ui.page[S_LEVEL] = 3;
    for op in 0..6 {
        tap_act(&mut a, Act::OpOn(op));
        assert!(!a.op_on[op]);
    }
    render(&mut p, 8);
    assert!(rms(&render(&mut p, 10)) < all * 0.05, "six switches off, silence");
    tap_act(&mut a, Act::OpOn(2));
    render(&mut p, 8);
    let one = rms(&render(&mut p, 10));
    assert!(one > all * 0.1 && one < all, "one operator back is part of the sound ({one} of {all})");
    // the MUTE page shows each switch as a pipe: full when on
    let cols: Vec<bool> = a.widgets().iter().filter_map(|w| match &w.kind { Kind::Col(c) if matches!(w.act, Some(Act::OpOn(_))) => Some(c.v > 0.5), _ => None }).collect();
    assert_eq!(cols, vec![false, false, true, false, false, false]);
}

#[test]
fn an_edit_is_heard_on_the_note_that_is_held() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    key(&mut a, 60, true);
    render(&mut p, 10);
    let before = rms(&render(&mut p, 10));
    assert!(before > 0.02);
    // drag operator 1's OUT LEVEL to nothing on the LEVEL screen
    on_screen(&mut a, S_LEVEL);
    a.ui.page[S_LEVEL] = 0;
    let w = find_col(&mut a, Tgt::F(Field::Op(0, OpF::Out))).unwrap();
    drag_col(&mut a, &w, 150.0, 150.0 + 260.0);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 0);
    render(&mut p, 6);
    assert!(rms(&render(&mut p, 10)) < before * 0.05, "the held note followed the edit without being cut and restarted");
    // and back up: the same note sounds again
    drag_col(&mut a, &w, 350.0, 350.0 - 260.0);
    render(&mut p, 6);
    assert!(rms(&render(&mut p, 10)) > before * 0.5);
}

#[test]
fn the_envelope_cards_are_dragged_by_their_points() {
    let mut v = sine_voice(31, 99, "ENV");
    for (i, (r, l)) in [(80, 99), (40, 70), (30, 60), (50, 0)].iter().enumerate() {
        v.set(Field::Op(0, OpF::Rate(i as u8)), *r);
        v.set(Field::Op(0, OpF::Level(i as u8)), *l);
    }
    let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
    let mut a = app(&dir);
    on_screen(&mut a, S_ENV);
    a.ui.page[S_ENV] = 0;
    let g = ui::card_geo(0);
    let pts = |a: &DexedApp| {
        let (rt, lv) = ui::env_values(&a.edit, false, 0);
        g.points(rt, lv)
    };
    // point 2: pull it up and to the right (a higher level, a slower rate)
    let p2 = pts(&a)[2];
    a.pointer(p2.0, p2.1);
    assert!(matches!(a.drag, Some(Drag::Env { pt: 2, peg: false, op: 0 })), "the nearest handle is taken");
    a.pointer(p2.0 + 20.0, p2.1 - 12.0);
    a.pointer(-1.0, -1.0);
    assert!(a.edit.get(Field::Op(0, OpF::Level(1))) > 70, "a higher level: {}", a.edit.get(Field::Op(0, OpF::Level(1))));
    assert!(a.edit.get(Field::Op(0, OpF::Rate(1))) < 40, "a slower rate: {}", a.edit.get(Field::Op(0, OpF::Rate(1))));
    assert_eq!(a.edit.get(Field::Op(0, OpF::Level(0))), 99, "the other stages stay");
    assert_eq!(a.ui.lit, Tgt::F(Field::Op(0, OpF::Level(1))), "the platter is on the level of the point just dragged");
    // point 4 (the release) down to level 0 is how the voice ends: drag it down and left (faster)
    let p4 = pts(&a)[4];
    a.pointer(p4.0, p4.1);
    a.pointer(p4.0 - 20.0, p4.1 + 40.0);
    a.pointer(-1.0, -1.0);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Level(3))), 0);
    assert!(a.edit.get(Field::Op(0, OpF::Rate(3))) > 50, "a faster release");
    // a touch on the card that misses every handle selects the operator and edits nothing
    let before = a.edit;
    let r = ui::eg_card_rect(3);
    tap(&mut a, r.x as f32 + 6.0, r.y as f32 + 4.0);
    assert_eq!(a.ui.sel, 3);
    assert_eq!(a.edit, before);
    // each of the six cards holds its own operator's envelope
    for op in 0..6 {
        let gc = ui::card_geo(op);
        let (rt, lv) = ui::env_values(&a.edit, false, op);
        let p1 = gc.points(rt, lv)[1];
        a.pointer(p1.0, p1.1);
        a.pointer(p1.0, p1.1 + 20.0);
        a.pointer(-1.0, -1.0);
        assert!(a.edit.get(Field::Op(op as u8, OpF::Level(0))) < lv[0] || lv[0] == 0, "operator {op}'s own card moved its own level");
    }
}

#[test]
fn the_pitch_envelope_is_dragged_the_same_way_and_its_rest_level_is_the_middle() {
    let mut a = app(&tmp());
    on_screen(&mut a, S_PEG);
    let g = ui::peg_geo();
    let pts = g.points([99; 4], [50; 4]);
    assert!((pts[0].1 - g.y_of(50)).abs() < 0.01);
    a.pointer(pts[1].0, pts[1].1);
    a.pointer(pts[1].0 + 20.0, g.y_of(90));
    a.pointer(-1.0, -1.0);
    assert!(a.edit.get(Field::G(GlobF::PegLevel(0))) >= 88);
    assert!(a.edit.get(Field::G(GlobF::PegRate(0))) < 99);
    assert_eq!(a.ui.lit, Tgt::F(Field::G(GlobF::PegLevel(0))));
    // a touch that misses every handle belongs to the background (it pans)
    let r = ui::PEG_RECT;
    assert!(!a.pointer_at(r.x as f32 + r.w as f32 - 6.0, r.y as f32 + 4.0, 0.0));
    a.pointer_at(-1.0, -1.0, 0.0);
}

#[test]
fn the_five_macros_move_the_sound_and_are_on_the_perform_screen() {
    // algorithm 5: operator 2 modulates operator 1
    let mut v = sine_voice(4, 99, "MACRO");
    v.set(Field::Op(1, OpF::Out), 60);
    let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
    let bright = |m: f32| {
        let mut a = app(&dir);
        let mut p = a.audio_processor().unwrap();
        a.kit_set_norm(C_BRIGHT, m);
        key(&mut a, 48, true);
        render(&mut p, 6);
        let out = render(&mut p, 30);
        let d: f32 = out.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>();
        d / out.iter().map(|x| x * x).sum::<f32>()
    };
    assert!(bright(1.0) > bright(0.5) * 1.3, "Bright adds harmonics: {} -> {}", bright(0.5), bright(1.0));
    assert!(bright(0.0) < bright(0.5), "and takes them away");
    // the pipes on the PERFORM screen's MACROS page
    let mut a = app(&dir);
    on_screen(&mut a, S_PERFORM);
    a.ui.page[S_PERFORM] = 1;
    for i in 0..N_MACROS {
        let w = find_col(&mut a, Tgt::K(C_BRIGHT + i)).unwrap_or_else(|| panic!("no pipe for {}", MACRO_NAMES[i]));
        drag_col(&mut a, &w, 300.0, 300.0 - 260.0);
        assert!(a.macros.0[i] > 0.99, "{}", MACRO_NAMES[i]);
        assert!((a.kit_norm(C_BRIGHT + i).unwrap() - 1.0).abs() < 0.01, "the same value is on the encoder and pad row");
        drag_col(&mut a, &w, 300.0, 300.0 + 260.0);
        assert!(a.macros.0[i] < 0.01);
    }
    // the encoder: a turn moves it, a press-reset puts it back
    a.kit_reset(C_ATTACK);
    a.kit_edit(C_ATTACK, 3);
    assert!(a.macros.0[2] > 0.5);
    a.kit_reset(C_ATTACK);
    assert_eq!(a.macros.0[2], 0.5);
    // the macros ride on top of the voice: the voice is untouched
    let stored = a.edit;
    a.kit_set_norm(C_BRIGHT, 1.0);
    a.kit_set_norm(C_TAIL, 1.0);
    assert_eq!(a.edit, stored);
    assert_ne!(a.sounding_voice(), stored);
    let cfg = kit_config();
    assert_eq!(cfg.routes.hand_r, Some(C_BRIGHT));
    assert!(cfg.hero.iter().flatten().filter(|&&c| (C_BRIGHT..=C_MOTION).contains(&c)).count() == 5, "all five are on the encoder pairs");
    assert_eq!(a.kit_control_count(), 13);
    assert_eq!(a.kit_label(C_MOTION), "Motion");
}

#[test]
fn a_longer_tail_and_a_faster_attack_are_heard() {
    let mut v = sine_voice(31, 99, "TAIL");
    v.set(Field::Op(0, OpF::Rate(0)), 60);
    v.set(Field::Op(0, OpF::Rate(3)), 60);
    let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
    let rise = |m: f32| {
        let mut a = app(&dir);
        let mut p = a.audio_processor().unwrap();
        a.kit_set_norm(C_ATTACK, m);
        key(&mut a, 60, true);
        let out = render(&mut p, 12);
        out.iter().position(|v| v.abs() > 0.01).unwrap_or(out.len())
    };
    assert!(rise(1.0) < rise(0.0), "a faster Attack starts sooner: {} vs {}", rise(1.0), rise(0.0));
    let left = |m: f32| {
        let mut a = app(&dir);
        let mut p = a.audio_processor().unwrap();
        a.kit_set_norm(C_TAIL, m);
        key(&mut a, 60, true);
        render(&mut p, 12);
        key(&mut a, 60, false);
        render(&mut p, 6);
        rms(&render(&mut p, 4))
    };
    assert!(left(1.0) > left(0.0) * 2.0, "a longer Tail still rings: {} vs {}", left(1.0), left(0.0));
}

// ---------------------------------------------------------------------------------------------------- the engine's real controls on the slide

#[test]
fn velocity_sensitivity_key_scaling_and_the_lfo_are_the_engines_and_change_the_sound() {
    // velocity sensitivity: a soft key is quieter than a hard one only when the operator listens to velocity
    let loud = |sens: i32, vel: u8| {
        let mut v = sine_voice(31, 99, "VEL");
        v.set(Field::Op(0, OpF::Velocity), sens);
        let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
        let mut a = app(&dir);
        let mut p = a.audio_processor().unwrap();
        let mut i = Input::default();
        i.midi_keys.0[60] = vel;
        a.tick(&i);
        render(&mut p, 10);
        rms(&render(&mut p, 10))
    };
    assert!((loud(0, 30) - loud(0, 120)).abs() < loud(0, 120) * 0.05, "sensitivity 0 ignores velocity");
    assert!(loud(7, 30) < loud(7, 120) * 0.6, "sensitivity 7 follows it ({} vs {})", loud(7, 30), loud(7, 120));
    // key level scaling: a negative right depth takes level off the notes above the break point
    let at = |depth: i32, note: usize| {
        let mut v = sine_voice(31, 99, "KLS");
        v.set(Field::Op(0, OpF::Break), 39);
        v.set(Field::Op(0, OpF::RDepth), depth);
        v.set(Field::Op(0, OpF::RCurve), 0);
        let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
        let mut a = app(&dir);
        let mut p = a.audio_processor().unwrap();
        key(&mut a, note, true);
        render(&mut p, 10);
        rms(&render(&mut p, 10))
    };
    assert!(at(99, 96) < at(0, 96) * 0.5, "level scaling quietens the high notes");
    assert!((at(99, 40) - at(0, 40)).abs() < at(0, 40) * 0.1, "and leaves the low ones");
    // the LFO's six shapes, its depth and its delay are voice fields the engine honours
    let wob = |wave: i32, depth: i32, delay: i32| {
        let mut v = sine_voice(31, 99, "LFO");
        v.set(Field::G(GlobF::LfoWave), wave);
        v.set(Field::G(GlobF::LfoSpeed), 60);
        v.set(Field::G(GlobF::LfoPitch), depth);
        v.set(Field::G(GlobF::LfoDelay), delay);
        v.set(Field::G(GlobF::PitchSens), 7);
        let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
        let mut a = app(&dir);
        let mut p = a.audio_processor().unwrap();
        key(&mut a, 60, true);
        render(&mut p, 8);
        let out = render(&mut p, 40);
        // the spread of the zero-crossing spacing is the pitch wobble
        let xs: Vec<usize> = out.windows(2).enumerate().filter(|(_, w)| w[0] <= 0.0 && w[1] > 0.0).map(|(i, _)| i).collect();
        let d: Vec<f32> = xs.windows(2).map(|w| (w[1] - w[0]) as f32).collect();
        let m = d.iter().sum::<f32>() / d.len().max(1) as f32;
        (d.iter().map(|x| (x - m).powi(2)).sum::<f32>() / d.len().max(1) as f32).sqrt()
    };
    let flat = wob(4, 0, 0);
    for wave in 0..6 {
        assert!(wob(wave, 99, 0) > flat + 0.05, "wave {wave} makes the pitch move ({} vs {flat})", wob(wave, 99, 0));
    }
    assert!(wob(4, 99, 99) < wob(4, 99, 0) * 0.5, "a long LFO delay holds the wobble back at the start of the note");
}

// ---------------------------------------------------------------------------------------------------- compare, store, recall

#[test]
fn compare_flips_between_your_edit_and_the_stored_voice_and_an_edit_ends_it() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "ORIGINAL")]))]);
    let mut a = app(&dir);
    on_screen(&mut a, S_LEVEL);
    a.ui.page[S_LEVEL] = 0;
    let w = find_col(&mut a, Tgt::F(Field::Op(0, OpF::Out))).unwrap();
    drag_col(&mut a, &w, 150.0, 150.0 + 300.0);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 0);
    assert!(a.dirty());
    on_screen(&mut a, S_VOICES);
    tap_act(&mut a, Act::Compare);
    assert!(a.compare);
    assert_eq!(a.sounding_voice().get(Field::Op(0, OpF::Out)), 99, "B is the stored voice");
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 0, "and the edit is kept");
    on_screen(&mut a, S_LEVEL);
    let shown = find_col(&mut a, Tgt::F(Field::Op(0, OpF::Out))).unwrap();
    assert!(matches!(&shown.kind, Kind::Col(c) if c.txt == "99"), "the screen shows what is sounding");
    on_screen(&mut a, S_VOICES);
    tap_act(&mut a, Act::Compare);
    assert!(!a.compare);
    assert_eq!(a.sounding_voice().get(Field::Op(0, OpF::Out)), 0);
    // an edit while comparing leaves compare and lands on the edit buffer
    tap_act(&mut a, Act::Compare);
    on_screen(&mut a, S_LEVEL);
    drag_col(&mut a, &w, 150.0, 150.0 - 300.0);
    assert!(!a.compare);
}

#[test]
fn recall_undoes_the_edits_and_loading_another_voice_drops_them() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "ONE"), sine_voice(31, 80, "TWO")]))]);
    let mut a = app(&dir);
    a.edit_field(Field::G(GlobF::Feedback), 6);
    assert!(a.dirty());
    on_screen(&mut a, S_VOICES);
    tap_act(&mut a, Act::Recall);
    assert!(!a.dirty());
    assert_eq!(a.edit.get(Field::G(GlobF::Feedback)), 0);
    a.edit_field(Field::G(GlobF::Feedback), 6);
    on_screen(&mut a, S_HOME);
    tap_hdr(&mut a, Act::Next);
    assert_eq!(a.voice_name(), "TWO");
    assert!(!a.dirty(), "a new voice starts clean");
    tap_hdr(&mut a, Act::Prev);
    assert_eq!(a.edit.get(Field::G(GlobF::Feedback)), 0, "the edit was not kept");
}

#[test]
fn store_writes_my_voices_over_its_own_slot_and_a_rename_makes_a_new_one() {
    let presets = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "ONE")]))]);
    let saves = tmp();
    let mut a = new_app(&presets, &saves);
    on_screen(&mut a, S_VOICES);
    a.edit_field(Field::G(GlobF::Feedback), 5);
    tap_act(&mut a, Act::Store);
    let ub = a.user_bank();
    assert_eq!(a.banks[ub].voices.len(), 1);
    assert_eq!((a.bank, a.voice), (ub, 0), "now on the stored copy");
    assert!(!a.dirty());
    assert!(a.status().contains("MY VOICES 01"));
    assert!(saves.join("my_voices.syx").exists());
    let b = new_app(&presets, &saves);
    assert_eq!(b.banks[b.user_bank()].voices.len(), 1);
    assert_eq!(b.banks[b.user_bank()].voices[0].get(Field::G(GlobF::Feedback)), 5);
    a.edit_field(Field::G(GlobF::Feedback), 2);
    tap_act(&mut a, Act::Store);
    assert_eq!(a.banks[ub].voices.len(), 1);
    assert_eq!(a.banks[ub].voices[0].get(Field::G(GlobF::Feedback)), 2);
    // a new name is a new voice
    a.ui.kb = None;
    tap_act(&mut a, Act::Rename);
    assert_eq!(a.ui.kb, Some(Kb::Name));
    for _ in 0..12 {
        tap_act(&mut a, Act::KeyBack);
    }
    for c in "COPY".chars() {
        tap_act(&mut a, Act::Key(c));
    }
    tap_act(&mut a, Act::KeyDone);
    assert_eq!(a.voice_name(), "COPY");
    tap_act(&mut a, Act::Store);
    assert_eq!(a.banks[ub].voices.len(), 2);
    assert_eq!(a.banks[ub].voices[0].name(), "ONE");
    assert_eq!(a.banks[ub].voices[1].name(), "COPY");
    for i in 0..40 {
        a.edit.set_name(&format!("V{i}"));
        let _ = a.store();
    }
    assert_eq!(a.banks[ub].voices.len(), 32);
    assert!(a.status().contains("FULL"));
}

#[test]
fn the_edit_buffer_survives_leaving_the_app_and_a_clean_app_writes_nothing() {
    let presets = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "ONE"), sine_voice(31, 90, "TWO")]))]);
    let saves = tmp();
    let mut a = new_app(&presets, &saves);
    a.on_exit();
    assert!(!saves.join("edit.syx").exists(), "nothing was touched, nothing is written");
    a.step_voice(1);
    a.edit_field(Field::G(GlobF::Feedback), 4);
    a.on_exit();
    let b = new_app(&presets, &saves);
    assert_eq!(b.voice_name(), "TWO");
    assert_eq!(b.edit.get(Field::G(GlobF::Feedback)), 4, "the edit is back");
    assert!(b.dirty(), "and still unsaved");
    assert_eq!(b.origin.get(Field::G(GlobF::Feedback)), 0, "against the stored voice it came from");
    assert_eq!((b.bank, b.voice), (0, 1));
}

// ---------------------------------------------------------------------------------------------------- voices and banks

#[test]
fn the_voices_screen_lists_the_96_factory_voices_by_category_and_loads_them() {
    use crate::app::PresetSource;
    let mut a = real_app();
    on_screen(&mut a, S_VOICES);
    let cats: Vec<String> = a.widgets().iter().filter_map(|w| match &w.kind { Kind::Cat { label, .. } => Some(label.clone()), _ => None }).collect();
    assert_eq!(&cats[..9], ["KEYS", "MALLETS & BELLS", "PLUCKED", "BASS", "ORGAN", "STRINGS & PADS", "BRASS & WINDS", "LEADS", "PERCUSSION"]);
    // 96 voices across the nine, from the real banks on disk
    let mut total = 0;
    for k in 0..9 {
        tap_act(&mut a, Act::Cat(k));
        let cells: Vec<Wd> = a.widgets().into_iter().filter(|w| matches!(w.kind, Kind::Cell { .. })).collect();
        total += a.voices_view().1.len();
        assert!(!cells.is_empty() && cells.len() <= 16);
        for w in &cells {
            let Kind::Cell { sub, .. } = &w.kind else { unreachable!() };
            assert!(sub.starts_with("BANK "), "every factory voice lives on a real bank: {sub}");
        }
    }
    assert_eq!(total, 96);
    // a tap on a cell loads that voice into the engine
    tap_act(&mut a, Act::Cat(4));
    let w = a.widgets().into_iter().find(|w| matches!(w.kind, Kind::Cell { .. })).unwrap();
    let Kind::Cell { name, .. } = w.kind.clone() else { unreachable!() };
    tap(&mut a, w.r.center().0, w.r.center().1);
    assert_eq!(a.voice_name().to_uppercase(), name);
    assert_eq!(PresetSource::entries(&a)[PresetSource::current(&a).unwrap()].category, "Organ");
    // the loaded voice is the lit cell
    assert!(a.widgets().iter().any(|w| matches!(&w.kind, Kind::Cell { on: true, name: n, .. } if *n == name)));
    // the bank steppers of HOME walk the real banks
    on_screen(&mut a, S_HOME);
    let b0 = a.bank;
    tap_hdr(&mut a, Act::BankNext);
    assert_ne!(a.bank, b0);
    tap_hdr(&mut a, Act::BankPrev);
    assert_eq!(a.bank, b0);
}

#[test]
fn init_random_and_mutate_do_what_they_say() {
    let mut a = real_app();
    on_screen(&mut a, S_VOICES);
    tap_act(&mut a, Act::Init);
    assert_eq!(a.edit.name(), "NEW VOICE");
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 99);
    assert_eq!(a.edit.get(Field::Op(1, OpF::Out)), 0);
    // random: a voice of the sheet, and not always the same one
    let mut seen = std::collections::HashSet::new();
    for _ in 0..8 {
        tap_act(&mut a, Act::Random);
        assert!(!a.dirty(), "a random voice is a stored voice");
        seen.insert(a.voice_name());
    }
    assert!(seen.len() >= 4, "random wanders: {seen:?}");
    // mutate: the edit changes a little, and is yours (unsaved); the same seed gives the same neighbour
    let base = a.edit;
    let mut b = real_app();
    b.edit = base;
    b.origin = base;
    a.mutate_voice(1234);
    b.mutate_voice(1234);
    assert_ne!(a.edit, base, "it changed");
    assert!(a.dirty());
    assert_eq!(a.edit, b.edit, "deterministic");
    let moved = Field::all().into_iter().filter(|f| a.edit.get(*f) != base.get(*f)).count();
    assert!(moved >= 6 && moved <= 90, "a nudge, not a new voice ({moved} fields)");
    assert_eq!(a.edit.algorithm(), base.algorithm());
    assert_eq!(a.edit.name(), base.name());
    // through the button
    let before = a.edit;
    tap_act(&mut a, Act::Mutate);
    assert_ne!(a.edit, before);
}

#[test]
fn the_bank_sheet_lists_banks_voices_searches_and_keeps_favourites() {
    let names = ["BELL ONE", "BELL TWO", "BASS ONE", "PAD ONE", "PAD TWO", "LEAD ONE", "ORGAN", "BRASS"];
    let voices: Vec<Dx7Voice> = names.iter().map(|n| sine_voice(31, 99, n)).collect();
    let dir = presets_with(&[("Bells/a.syx", bulk_dump(&voices)), ("Other/b.syx", bulk_dump(&[sine_voice(31, 99, "ELSEWHERE")]))]);
    let saves = tmp();
    let mut a = new_app(&dir, &saves);
    on_screen(&mut a, S_VOICES);
    tap_act(&mut a, Act::OpenSheet);
    assert_eq!(a.focus_panel(), Some(S_VOICES));
    let labels = |a: &DexedApp| -> Vec<String> { a.widgets().iter().filter_map(|w| match &w.kind { Kind::Btn { label, .. } if matches!(w.act, Some(Act::Voice(_))) => Some(label.clone()), _ => None }).collect() };
    assert_eq!(a.filtered().len(), 32, "a bulk dump is 32 voices (the rest INIT VOICE)");
    assert_eq!(labels(&a).len(), 5, "five rows show");
    tap_act(&mut a, Act::VoiceScroll(1));
    assert_eq!(a.ui.voice_top, 5);
    for _ in 0..10 {
        tap_act(&mut a, Act::VoiceScroll(1));
    }
    assert_eq!(a.ui.voice_top, 27, "stops at the last page");
    tap_act(&mut a, Act::Search);
    assert_eq!(a.ui.kb, Some(Kb::Search));
    assert!(a.wide_modal());
    for c in "pad".chars() {
        tap_act(&mut a, Act::Key(c.to_ascii_uppercase()));
    }
    assert_eq!(a.ui.search, "PAD");
    tap_act(&mut a, Act::KeyDone);
    assert_eq!(a.filtered().iter().map(|f| f.1.clone()).collect::<Vec<_>>(), vec!["PAD ONE", "PAD TWO"]);
    assert_eq!(a.ui.voice_top, 0);
    tap_act(&mut a, Act::Voice(4));
    assert_eq!(a.voice_name(), "PAD TWO");
    assert_eq!((a.bank, a.voice), (0, 4));
    a.ui.search.clear();
    tap_act(&mut a, Act::Fav(1));
    tap_act(&mut a, Act::FavOnly);
    assert_eq!(a.filtered().iter().map(|f| f.1.clone()).collect::<Vec<_>>(), vec!["BELL TWO"]);
    let b = new_app(&dir, &saves);
    assert!(b.is_fav("Bells", "BELL TWO"), "favourites are on disk");
    tap_act(&mut a, Act::Fav(1));
    tap_act(&mut a, Act::CloseSheet);
    tap_act(&mut a, Act::OpenSheet);
    assert!(a.filtered().is_empty(), "unstarred, gone from the favourites list");
    tap_act(&mut a, Act::FavOnly);
    tap_act(&mut a, Act::Bank(1));
    assert_eq!(a.filtered()[0].1, "ELSEWHERE");
    tap_act(&mut a, Act::Voice(0));
    assert_eq!(a.bank_name(), "Other");
    tap_act(&mut a, Act::Search);
    tap_act(&mut a, Act::Key('X'));
    tap_act(&mut a, Act::KeyCancel);
    assert!(a.ui.search.is_empty() && a.ui.kb.is_none());
    assert!(!a.wide_modal());
}

#[test]
fn export_writes_dx7_sysex_that_reads_back_and_import_picks_up_files_from_the_inbox() {
    let dir = presets_with(&[("Bells/a.syx", bulk_dump(&[sine_voice(31, 99, "BELL ONE"), sine_voice(5, 80, "BELL TWO")]))]);
    let saves = tmp();
    let mut a = new_app(&dir, &saves);
    on_sheet(&mut a);
    tap_act(&mut a, Act::ExportBank);
    let file = saves.join("export/Bells.syx");
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(bytes.len(), 4104);
    assert_eq!(parse_syx(&bytes), a.banks[0].voices, "the exported bank is the bank");
    tap_act(&mut a, Act::ExportBank);
    assert!(saves.join("export/Bells_2.syx").exists(), "an export never overwrites an older one");
    a.edit_field(Field::G(GlobF::Feedback), 3);
    tap_act(&mut a, Act::ExportVoice);
    let one = std::fs::read(saves.join("export/BELL_ONE.syx")).unwrap();
    assert_eq!(one.len(), 163);
    assert_eq!(parse_syx(&one), vec![a.edit], "a single-voice dump of the edit buffer, edits included");
    tap_act(&mut a, Act::Import);
    assert!(a.status().contains("NOTHING"));
    std::fs::create_dir_all(saves.join("inbox")).unwrap();
    std::fs::copy(&file, saves.join("inbox/FROM_FRIEND.syx")).unwrap();
    std::fs::copy(saves.join("export/BELL_ONE.syx"), saves.join("inbox/one.syx")).unwrap();
    std::fs::write(saves.join("inbox/notes.txt"), "not a bank").unwrap();
    std::fs::write(saves.join("inbox/broken.syx"), [0xF0, 0x43, 0x00]).unwrap();
    tap_act(&mut a, Act::Import);
    assert!(a.status().contains("2 BANKS"), "{}", a.status());
    let names: Vec<&str> = a.banks.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, vec!["Bells", "In: FROM_FRIEND", "In: one", "My Voices"], "inbox banks sit before My Voices; junk is ignored");
    assert_eq!(a.banks[1].voices, a.banks[0].voices, "the round trip is exact");
    assert_eq!(a.banks[2].voices.len(), 1);
    assert_eq!(a.bank_name(), "Bells", "the loaded voice's bank is still the loaded bank");
    assert_eq!(a.voice_name(), "BELL ONE");
}

#[test]
fn the_preset_sheet_still_lists_and_loads_banks_and_my_voices() {
    use crate::app::PresetSource;
    let dir = presets_with(&[("Bells/a.syx", bulk_dump(&[sine_voice(31, 99, "BELL ONE")]))]);
    let mut a = app(&dir);
    let first = PresetSource::entries(&a).iter().position(|e| e.category == "Imported").unwrap();
    assert_eq!(PresetSource::entries(&a).len(), listing().presets.len() + 32, "the 96 factory rows, then this bank's 32 under Imported");
    assert_eq!(PresetSource::current(&a), Some(first));
    assert!(PresetSource::load(&mut a, first + 1));
    assert_eq!(a.voice, 1);
    a.edit.set_name("MINE");
    let idx = PresetSource::save_user(&mut a, "My patch", "x").unwrap();
    assert_eq!(PresetSource::entries(&a)[idx].name, "My patch");
    assert!(PresetSource::categories(&a).contains(&"Imported".to_string()));
    // randomize and mutate of the sheet still work
    PresetSource::randomize(&mut a, 7);
    PresetSource::mutate(&mut a, 3);
}

// ---------------------------------------------------------------------------------------------------- HOME: play, macros, spring

#[test]
fn a_finger_on_the_spectrum_plays_a_note_a_semitone_a_zone_and_lifts_it() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    on_screen(&mut a, S_HOME);
    // zone 0 is C3 (130.8 Hz), zone 12 an octave above it
    a.pointer(24.0 + 10.0, 200.0);
    a.tick(&Input::default());
    let low = render(&mut p, 20);
    assert!(rms(&low) > 0.01, "the finger plays");
    assert!((hz(&low[2000..]) - 130.8).abs() < 6.0, "zone 0 is C3: {}", hz(&low[2000..]));
    // slide to zone 12: the old note ends, the new one starts
    a.pointer(24.0 + 47.0 * 12.0 + 10.0, 200.0);
    a.tick(&Input::default());
    render(&mut p, 10);
    let high = render(&mut p, 20);
    assert!((hz(&high[2000..]) - 261.6).abs() < 10.0, "zone 12 is C4: {}", hz(&high[2000..]));
    // up presses harder (aftertouch), down lets go; a lift ends the note and the pressure springs back
    a.pointer(24.0 + 47.0 * 12.0 + 10.0, 120.0);
    assert!(a.p.pressure.get() > 0.9, "up is pressure ({})", a.p.pressure.get());
    a.pointer(24.0 + 47.0 * 12.0 + 10.0, 280.0);
    assert!(a.p.pressure.get() < 0.05);
    a.pointer(-1.0, -1.0);
    a.tick(&Input::default());
    render(&mut p, 40);
    assert!(rms(&render(&mut p, 10)) < 0.01, "the lift ends the note");
    assert_eq!(a.p.pressure.get(), 0.0);
}

#[test]
fn pad_lock_keeps_a_screen_note_down_until_it_is_tapped_again() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    on_screen(&mut a, S_PERFORM);
    a.ui.page[S_PERFORM] = 0;
    let w = find_col(&mut a, Tgt::K(C_LOCK)).expect("a PAD LOCK switch");
    tap(&mut a, w.r.center().0, 200.0);
    assert!(a.lock);
    on_screen(&mut a, S_HOME);
    tap(&mut a, 24.0 + 47.0 * 4.0 + 10.0, 200.0);
    a.tick(&Input::default());
    render(&mut p, 30);
    assert!(rms(&render(&mut p, 10)) > 0.01, "the note stays after the finger left");
    tap(&mut a, 24.0 + 47.0 * 4.0 + 10.0, 200.0);
    a.tick(&Input::default());
    render(&mut p, 60);
    assert!(rms(&render(&mut p, 10)) < 0.01, "a second tap lets it go");
    // locking off with notes held lets them all go
    tap(&mut a, 24.0 + 10.0, 200.0);
    a.tick(&Input::default());
    render(&mut p, 30);
    assert!(rms(&render(&mut p, 10)) > 0.01);
    a.set_lock(false);
    a.tick(&Input::default());
    render(&mut p, 60);
    assert!(rms(&render(&mut p, 10)) < 0.01);
}

#[test]
fn the_home_macros_set_level_bend_mod_and_pressure_and_the_bend_springs_back() {
    let mut a = app(&tmp());
    on_screen(&mut a, S_HOME);
    let m = |a: &DexedApp, i: usize| a.widgets().into_iter().filter(|w| matches!(w.kind, Kind::Macro { .. })).nth(i).unwrap();
    // LEVEL: sideways, one bar width is the whole range
    let w = m(&a, 0);
    a.pointer(w.r.x as f32 + 170.0, w.r.y as f32 + 30.0);
    a.pointer(w.r.x as f32 + 170.0 - 190.0 + 160.0 - 160.0, w.r.y as f32 + 30.0);
    a.pointer(-1.0, -1.0);
    assert!(a.level() < 0.01, "dragged to the left end");
    // BEND: held it bends, let go it springs back to the middle
    let w = m(&a, 1);
    a.pointer(w.r.x as f32 + 10.0, w.r.y as f32 + 30.0);
    a.pointer(w.r.x as f32 + 10.0 + 190.0, w.r.y as f32 + 30.0);
    assert!(a.bend() > 0.45, "bent up ({})", a.bend());
    assert_eq!(a.ui.lit, Tgt::K(C_BEND));
    a.pointer(-1.0, -1.0);
    assert_eq!(a.bend(), 0.0, "springs back");
    // MOD and PRESSURE stay where they are put
    let w = m(&a, 2);
    a.pointer(w.r.x as f32 + 10.0, w.r.y as f32 + 30.0);
    a.pointer(w.r.x as f32 + 10.0 + 95.0, w.r.y as f32 + 30.0);
    a.pointer(-1.0, -1.0);
    assert!((a.modwheel() - 0.5).abs() < 0.02, "{}", a.modwheel());
    let w = m(&a, 3);
    a.pointer(w.r.x as f32 + 10.0, w.r.y as f32 + 30.0);
    a.pointer(w.r.x as f32 + 10.0 + 190.0, w.r.y as f32 + 30.0);
    a.pointer(-1.0, -1.0);
    assert!(a.pressure() > 0.99);
}

#[test]
fn the_bend_range_is_a_control_and_a_wider_range_bends_further() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let pitch = |range: i32| {
        let mut a = app(&dir);
        let mut p = a.audio_processor().unwrap();
        a.set_ctl(C_BENDRANGE, (range - 1) as f32 / 11.0);
        assert_eq!(a.bend_range(), range);
        key(&mut a, 60, true);
        a.p.bend.set(1.0);
        render(&mut p, 12);
        hz(&render(&mut p, 30))
    };
    let (two, twelve) = (pitch(2), pitch(12));
    let base = 261.6;
    assert!((two / base - 2f32.powf(2.0 / 12.0)).abs() < 0.03, "+2 st: {two}");
    assert!((twelve / base - 2.0).abs() < 0.04, "+12 st: {twelve}");
    let a = app(&dir);
    assert_eq!(a.ctl(C_BENDRANGE).0, "+-2 st", "the default is the DX7's two semitones");
}

#[test]
fn the_perform_screen_has_octave_bend_range_sustain_lock_layer_and_touch() {
    let mut a = app(&tmp());
    on_screen(&mut a, S_PERFORM);
    a.ui.page[S_PERFORM] = 0;
    for k in [C_OCTAVE, C_BENDRANGE, C_SUSTAIN, C_LOCK, C_LAYER, C_TOUCH] {
        assert!(find_col(&mut a, Tgt::K(k)).is_some(), "control {k} has a pipe");
    }
    // octave: stepped, seven positions
    let w = find_col(&mut a, Tgt::K(C_OCTAVE)).unwrap();
    drag_col(&mut a, &w, 200.0, 200.0 - 300.0);
    assert_eq!(a.octave(), 3);
    drag_col(&mut a, &w, 200.0, 200.0 + 300.0);
    assert_eq!(a.octave(), -3);
    // sustain flips on a tap and holds the key's note after its release
    let w = find_col(&mut a, Tgt::K(C_SUSTAIN)).unwrap();
    tap(&mut a, w.r.center().0, 200.0);
    assert!(a.p.sustain.load(Ordering::Relaxed));
    tap(&mut a, w.r.center().0, 200.0);
    assert!(!a.p.sustain.load(Ordering::Relaxed));
    // the grid layer cycles the pad layers: KEYS, CONTROLS, MOMENTS
    assert_eq!(a.grid_mode_label(), Some("KEYS"));
    let w = find_col(&mut a, Tgt::K(C_LAYER)).unwrap();
    drag_col(&mut a, &w, 300.0, 300.0 - 104.0);
    assert_eq!(a.grid_mode_label(), Some("CONTROLS"), "half a pipe up is the middle layer");
    drag_col(&mut a, &w, 300.0, 300.0 - 260.0);
    assert_eq!(a.grid_mode_label(), Some("MOMENTS"));
    drag_col(&mut a, &w, 100.0, 100.0 + 260.0);
    assert_eq!(a.grid_mode_label(), Some("KEYS"));
    a.set_ctl(C_LAYER, 1.0);
    assert_eq!(a.grid_mode_label(), Some("MOMENTS"));
    // the hardware's own way to the layer is the same state
    a.toggle_grid_mode();
    assert_eq!(a.ctl(C_LAYER).0, "KEYS");
    // touch: the velocity of a note played from the screen
    let w = find_col(&mut a, Tgt::K(C_TOUCH)).unwrap();
    drag_col(&mut a, &w, 300.0, 300.0 + 300.0);
    assert!(a.p.touch.get() < 0.01);
    assert!(a.supports_pad_lock(), "the shell's MIDI-arm pad lock is still offered");
}

// ---------------------------------------------------------------------------------------------------- the platter

fn turn(a: &mut DexedApp, angle: &mut f64, by: f64, fine: bool) {
    *angle += by;
    let mut i = Input::default();
    i.platter = crate::platter::Reading { angle: *angle, velocity: 1.0, touched: true, present: true, stamp_us: 0 };
    i.shoulders[0] = fine;
    a.tick(&i);
}

#[test]
fn the_platter_turns_the_lit_value() {
    let mut a = app(&tmp());
    let mut angle = 0.0;
    a.edit_field(Field::Op(0, OpF::Out), 50);
    a.ui.lit = Tgt::F(Field::Op(0, OpF::Out));
    turn(&mut a, &mut angle, 0.0, false);
    turn(&mut a, &mut angle, std::f64::consts::TAU * 0.1, false);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 60, "a tenth of a turn is ten steps of a 0 to 99 value");
    turn(&mut a, &mut angle, -std::f64::consts::TAU * 0.05, false);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 55, "and back");
    turn(&mut a, &mut angle, std::f64::consts::TAU * 0.1, true);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 57, "L1 held is five times finer");
    // a stepped parameter moves a step per notch
    a.ui.lit = Tgt::F(Field::G(GlobF::LfoWave));
    let w0 = a.edit.get(Field::G(GlobF::LfoWave));
    turn(&mut a, &mut angle, std::f64::consts::TAU / 12.0, false);
    assert_eq!(a.edit.get(Field::G(GlobF::LfoWave)) as i32, (w0 as i32 + 1).min(5));
    // an app control: the octave, a step a notch, clamped
    a.ui.lit = Tgt::K(C_OCTAVE);
    turn(&mut a, &mut angle, std::f64::consts::TAU / 12.0, false);
    assert_eq!(a.octave(), 1);
    for _ in 0..8 {
        turn(&mut a, &mut angle, std::f64::consts::TAU / 12.0, false);
    }
    assert_eq!(a.octave(), 3);
    // a smooth control: a whole turn is the range
    a.ui.lit = Tgt::K(C_LEVEL);
    a.p.level.set(0.2);
    turn(&mut a, &mut angle, std::f64::consts::TAU * 0.25, false);
    assert!((a.level() - 0.45).abs() < 0.01, "{}", a.level());
    // a hand that lets go and comes back does not jump
    let mut i = Input::default();
    i.platter = crate::platter::Reading { angle: 99.0, touched: false, present: true, ..Default::default() };
    a.tick(&i);
    let before = a.level();
    turn(&mut a, &mut angle, 5.0, false);
    assert_eq!(a.level(), before, "the first reading of a new touch only anchors");
    // dragging a pipe lights it, so the platter follows the finger's last control
    on_screen(&mut a, S_LEVEL);
    a.ui.page[S_LEVEL] = 0;
    let w = find_col(&mut a, Tgt::F(Field::Op(3, OpF::Out))).unwrap();
    tap(&mut a, w.r.center().0, 200.0);
    assert_eq!(a.ui.lit, Tgt::F(Field::Op(3, OpF::Out)));
    let (name, txt) = a.lit_name();
    assert_eq!(name, "OUT LEVEL OP 4");
    assert_eq!(txt, a.edit.get(Field::Op(3, OpF::Out)).to_string());
}

// ---------------------------------------------------------------------------------------------------- the picture

/// Every state the slide can be in, as (tag, setup).
fn states() -> Vec<(String, Box<dyn Fn(&mut DexedApp)>)> {
    let mut v: Vec<(String, Box<dyn Fn(&mut DexedApp)>)> = Vec::new();
    for s in 0..ui::SCREENS {
        let pages = match s {
            S_LEVEL => 4,
            S_RATIO => 3,
            S_ENV | S_PERFORM => 2,
            _ => 1,
        };
        for pg in 0..pages {
            v.push((format!("screen {s} page {pg}"), Box::new(move |a: &mut DexedApp| {
                on_screen(a, s);
                a.ui.page[s] = pg;
            })));
        }
    }
    v.push(("sheet".into(), Box::new(|a: &mut DexedApp| on_sheet(a))));
    v.push(("search".into(), Box::new(|a: &mut DexedApp| {
        on_sheet(a);
        a.ui.kb = Some(Kb::Search);
    })));
    v.push(("name".into(), Box::new(|a: &mut DexedApp| {
        on_screen(a, S_VOICES);
        a.ui.kb = Some(Kb::Name);
    })));
    v
}

#[test]
fn every_widget_sits_inside_its_screen_and_nothing_interactive_overlaps() {
    let mut a = real_app();
    for dark in [false, true] {
        a.dark = dark;
        for (tag, setup) in states() {
            for sel in [0usize, 5] {
                a.ui = ui::State::default();
                a.ui.sel = sel;
                setup(&mut a);
                a.say("A STATUS LINE");
                let ws = a.widgets();
                let tag = format!("{tag} sel {sel}");
                let interactive = |w: &Wd| w.act.is_some() || matches!(w.kind, Kind::Col(_) | Kind::Hero | Kind::Macro { .. } | Kind::EgCard { .. } | Kind::EgBig);
                for w in &ws {
                    if w.fixed {
                        assert!(w.r.x >= 0 && w.r.y >= 0 && w.r.x + w.r.w <= ui::W && w.r.y + w.r.h <= ui::H, "{tag}: fixed {:?} leaves the window", w.r);
                    } else {
                        let s = (w.r.x / ui::W) as usize;
                        assert!(w.r.x >= ui::sx(s) && w.r.x + w.r.w <= ui::sx(s) + ui::W, "{tag}: {:?} {:?} crosses a screen edge", w.kind, w.r);
                        assert!(w.r.y >= ui::TOP - 6 && w.r.y + w.r.h <= ui::BAR_Y, "{tag}: {:?} {:?} leaves the content band", w.kind, w.r);
                    }
                    if interactive(w) {
                        assert!(w.r.w >= 40 && w.r.h >= 24, "{tag}: {:?} is {}x{}", w.act, w.r.w, w.r.h);
                    }
                    assert!(w.r.y + w.r.h <= ui::BAR_Y || w.fixed || matches!(w.kind, Kind::Cover), "{tag}: {:?} reaches into the bar", w.kind);
                }
                let touch: Vec<&Wd> = ws.iter().filter(|w| interactive(w) && !matches!(w.kind, Kind::Cover)).collect();
                for (i, p) in touch.iter().enumerate() {
                    for q in &touch[i + 1..] {
                        if p.fixed != q.fixed {
                            continue;
                        }
                        let apart = p.r.x + p.r.w <= q.r.x || q.r.x + q.r.w <= p.r.x || p.r.y + p.r.h <= q.r.y || q.r.y + q.r.h <= p.r.y;
                        assert!(apart, "{tag}: {:?} {:?} and {:?} {:?} overlap", p.kind, p.r, q.kind, q.r);
                    }
                }
            }
        }
    }
}

#[test]
fn no_text_is_smaller_than_14_pixels() {
    let src = include_str!("ui.rs");
    assert!(!src.contains("Fnt::"), "the 6 x 12 font is not used");
    assert!(!src.to_lowercase().contains(&["kn", "ob"].concat()), "glass apps do not use that word");
    let mut seen = 0;
    for part in src.split("Face::").skip(1) {
        let name: String = part.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let size: String = name.chars().skip(1).collect();
        let n: u32 = size.parse().unwrap_or_else(|_| panic!("a face with no size: {name}"));
        assert!(n >= 14, "Face::{name} is under 14 pixels");
        seen += 1;
    }
    assert!(seen > 20, "the scan saw the faces ({seen})");
}

fn px_at(px: &[u8], x: usize, y: usize) -> u32 {
    let i = (y * 800 + x) * 4;
    (px[i] as u32) << 16 | (px[i + 1] as u32) << 8 | px[i + 2] as u32
}

#[test]
fn the_theme_toggle_flips_light_and_dark_and_is_remembered() {
    let presets = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "ONE")]))]);
    let saves = tmp();
    let mut a = new_app(&presets, &saves);
    assert!(!a.dark, "no choice yet and the system is light in a test");
    let (l, d) = (ui::pal(false), ui::pal(true));
    assert_eq!(px_at(&a.paint_at(0), 790, 150), l.paper);
    tap_act(&mut a, Act::Theme);
    assert!(a.dark);
    assert_eq!(px_at(&a.paint_at(0), 790, 150), d.paper, "dark paper");
    assert!(saves.join("theme.txt").exists());
    let b = new_app(&presets, &saves);
    assert!(b.dark, "the choice is remembered");
    tap_act(&mut a, Act::Theme);
    assert!(!new_app(&presets, &saves).dark);
    // the two palettes are the spec's
    assert_eq!((l.paper, l.paper2, l.ink, l.dim, l.hair, l.red, l.blue, l.yel), (0xece7dc, 0xddd6c6, 0x1c1a17, 0x6f695e, 0xc4bcab, 0xc62f1a, 0x1f48a3, 0xe6b422));
    assert_eq!((d.paper, d.paper2, d.ink, d.dim, d.hair, d.red, d.blue, d.yel), (0x17150f, 0x26231c, 0xefe9dc, 0xa29b8b, 0x3b372e, 0xd9452e, 0x6f93f0, 0xe6b422));
    // every pixel of a picture is one of the palette's flat colours or an anti-aliased blend of two of them (no gradients)
    let mut c = std::collections::HashSet::new();
    let px = a.paint_at(0);
    for y in (0..432).step_by(3) {
        for x in (0..800).step_by(3) {
            c.insert(px_at(&px, x, y));
        }
    }
    assert!(c.len() < 400, "a flat picture has few colours ({})", c.len());
}

#[test]
fn the_bottom_bar_is_position_only_and_matches_the_shells_slider() {
    let a = real_app();
    assert!(a.wide_own_bar());
    let (tw, labels) = ui::bar_geometry(0);
    let pan = Pan::new(&SPEC, VIEW_W);
    assert_eq!(pan.thumb(784).1, tw, "the thumb is the share of the slide the window shows");
    for i in 0..10 {
        assert_eq!(pan.label_x(i, 784), labels[i], "section {i}'s name sits where the shell hit-tests it");
    }
    assert_eq!(SPEC.count(), 10);
    assert_eq!(SPEC.canvas_w(), 8000);
    for i in 0..10 {
        assert_eq!(SPEC.rest_offset(i, 800), 800.0 * i as f32, "a screen rests exactly on its 800 px");
        assert_eq!(ui::NAMES[i], SPEC.panels[i].name);
    }
    assert_eq!(ui::NAMES, ["HOME", "VOICES", "ALGORITHM", "LEVEL", "RATIO", "DETUNE", "ENVELOPE", "PITCH EG", "VOICE", "PERFORM"]);
    // through the shell: no chrome of its own, no platter tile, and the frame is the app's own picture
    let mut a = real_app();
    let mut shell = WideShell::new();
    let mut input = Input::default();
    shell.step(&mut a, "Dexed", &mut input, 0.033);
    assert!(shell.pan_of(&a, "Dexed").unwrap().toggle().is_none(), "the app keeps the platter and offers no tile");
    assert_eq!(shell.owner(), Owner::App);
    let off = shell.pan_of(&a, "Dexed").unwrap().offset().round() as i32;
    let f = shell.frame(&mut a, "Dexed").unwrap();
    assert_eq!(f.frame_rgba, a.paint_window(off, VIEW_W, 432), "the shell draws nothing over the slide");
    // and the thumb moves with the view
    let bar = |a: &mut DexedApp, x: i32| {
        let px = a.paint_at(x);
        (0..800).filter(|&xx| px_at(&px, xx, ui::BAR_Y as usize + 22) == ui::pal(false).ink).count()
    };
    assert!(bar(&mut a, 0) > 60 && bar(&mut a, 3600) > 60, "a thumb is drawn at both ends");
    let first = |a: &mut DexedApp, x: i32| {
        let px = a.paint_at(x);
        (0..800).find(|&xx| px_at(&px, xx, ui::BAR_Y as usize + 22) == ui::pal(false).ink).unwrap()
    };
    assert!(first(&mut a, 0) < 20 && first(&mut a, 7200) > 700 - 80 && first(&mut a, 3600) > 300 && first(&mut a, 3600) < 450);
}

#[test]
fn the_slide_is_ten_screens_of_800_and_the_platter_does_not_pan() {
    assert_eq!(SPEC.count(), 10);
    assert!(SPEC.panels.iter().all(|p| p.width == 800));
    assert_eq!((SPEC.gap, SPEC.margin), (0, 0));
    let mut a = app(&tmp());
    assert!(a.platter().is_some(), "the platter belongs to the lit value");
    let mut shell = WideShell::new();
    let mut input = Input::default();
    let mut angle = 0.0f64;
    for k in 0..40 {
        angle += 0.05;
        input.platter = crate::platter::Reading { angle, velocity: 1.0, touched: true, present: true, stamp_us: k * 33_000 };
        shell.step(&mut a, "Dexed", &mut input, 0.033);
    }
    assert_eq!(shell.pan_of(&a, "Dexed").unwrap().offset(), 0.0, "turning the platter does not move the slide");
    assert_eq!(a.paint_window(0, VIEW_W, 432).len(), 800 * 432 * 4);
    assert_eq!(a.paint_window(7200, VIEW_W, 432).len(), 800 * 432 * 4);
}

#[test]
fn the_window_follows_the_view_and_the_header_stays_put() {
    let mut a = real_app();
    let px = |a: &mut DexedApp, x: i32| a.paint_window(x, VIEW_W, 432);
    let (p0, p1) = (px(&mut a, 0), px(&mut a, 1600));
    assert_ne!(p0, p1, "another screen is another picture");
    // the header's left half (the name) does not scroll
    let strip = |p: &[u8]| (0..60usize).flat_map(|y| p[(y * 800 * 4)..(y * 800 * 4 + 290 * 4)].to_vec()).collect::<Vec<u8>>();
    assert_eq!(strip(&p0), strip(&p1), "the header does not scroll");
    let mid = px(&mut a, 400);
    assert_ne!(mid, p0);
    assert_ne!(mid, px(&mut a, 800));
}

#[test]
fn a_finger_that_lands_on_a_control_keeps_it_while_the_view_moves() {
    let mut a = app(&tmp());
    let view = SPEC.rest_offset(S_LEVEL, ui::W);
    on_screen(&mut a, S_LEVEL);
    a.ui.page[S_LEVEL] = 0;
    let w = find_col(&mut a, Tgt::F(Field::Op(0, OpF::Out))).unwrap();
    a.edit_field(Field::Op(0, OpF::Out), 10);
    let (wx, wy) = (w.r.center().0 - view, 200.0);
    assert!(wx >= 0.0 && wx < 800.0, "the pipe is in the window at rest ({wx})");
    assert!(a.pointer_at(wx, wy, view), "the press landed on a control");
    assert!(a.pointer_at(wx + 300.0, wy - 100.0, view - 200.0));
    assert!(a.edit.get(Field::Op(0, OpF::Out)) > 40, "the pipe follows the finger while the view moves ({})", a.edit.get(Field::Op(0, OpF::Out)));
    a.pointer_at(-1.0, -1.0, 0.0);
    assert!(a.drag.is_none());
    // a press on nothing is not taken (the shell pans), and does not edit
    let before = a.edit;
    assert!(!a.pointer_at(30.0, 330.0, view), "an empty spot is not a control");
    a.pointer_at(-1.0, -1.0, 0.0);
    assert_eq!(a.edit, before);
    // the header's name at the window's own x, whatever the view
    assert!(a.pointer_at(100.0, 20.0, view));
    a.pointer_at(-1.0, -1.0, 0.0);
    assert_eq!(a.focus_panel(), Some(S_VOICES), "the name opens the VOICES screen");
}

#[test]
fn the_dpad_hops_a_screen_only_when_the_dial_has_nothing_to_turn() {
    let mut a = app(&tmp());
    let c = a.kit.focus_control().expect("a dial is focused");
    let step = |a: &mut DexedApp, nx: i32| {
        let mut i = Input::default();
        i.nav_x = nx;
        a.tick(&i);
        a.take_panel_hop()
    };
    a.kit_set_norm(c, 0.5);
    let before = a.kit_norm(c);
    assert_eq!(step(&mut a, 1), 0, "a dial that turns does not hop");
    assert_ne!(a.kit_norm(c), before, "the D-pad turned the focused dial");
    a.kit_set_norm(c, 1.0);
    assert_eq!(step(&mut a, 1), 1, "at the dial's end, right hops forward");
    assert_eq!(a.take_panel_hop(), 0, "and the request is taken once");
    a.kit_set_norm(c, 0.0);
    assert_eq!(step(&mut a, -1), -1, "at the other end, left hops back");
    assert_eq!(step(&mut a, 0), 0, "no press, no hop");
    let mut shell = WideShell::new();
    a.kit_set_norm(c, 1.0);
    let mut i = Input::default();
    i.nav_x = 1;
    a.tick(&i);
    let mut idle = Input::default();
    shell.step(&mut a, "Dexed", &mut idle, 0.033);
    assert_eq!(shell.pan_of(&a, "Dexed").unwrap().target_panel(), 1);
}

#[test]
fn a_tap_that_belongs_to_another_screen_brings_it_into_view() {
    let mut a = app(&tmp());
    on_screen(&mut a, S_HOME);
    tap_act(&mut a, Act::OpenSheet);
    assert_eq!(a.focus_panel(), Some(S_VOICES));
    assert_eq!(a.focus_panel(), None, "asked for once");
    a.act(Act::CloseSheet);
    tap(&mut a, 650.0, 62.0);
    assert_eq!(a.focus_panel(), Some(S_ALG));
}

#[test]
fn dexed_keeps_the_platter_and_the_other_platter_apps_are_untouched() {
    use crate::ui_kit::pan::platter_owner;
    assert_eq!(platter_owner(true, true, false, true), Owner::Slider);
    assert_eq!(platter_owner(true, false, false, true), Owner::App);
    assert_eq!(platter_owner(false, true, true, false), Owner::None, "an app that is not wide never sees the shell");
    // Scribble is a slide now (wide, its own bar), and the platter is still its own: the shell never takes it
    {
        let mut app = crate::apps::scribble::create(&ctx(), "scribble");
        assert!(app.wide().is_some() && app.wide_modal() && app.wide_own_bar());
        let mut input = Input::default();
        input.platter = crate::platter::Reading { angle: 1.5, velocity: 2.0, touched: true, present: true, stamp_us: 5 };
        let before = input.platter;
        let mut shell = WideShell::new();
        shell.step(app.as_mut(), "Scribble", &mut input, 0.033);
        assert_eq!(shell.owner(), Owner::App);
        assert_eq!(input.platter, before, "Scribble reads the platter as before");
    }
    for (name, mut app) in [
        ("Etch", crate::apps::etch::create(&ctx(), "etch")),
        ("FATHOM", crate::apps::fathom::create(&ctx(), "fathom")),
    ] {
        assert!(app.wide().is_none(), "{name} is not wide");
        let mut input = Input::default();
        input.platter = crate::platter::Reading { angle: 1.5, velocity: 2.0, touched: true, present: true, stamp_us: 5 };
        let before = input.platter;
        let mut shell = WideShell::new();
        assert!(shell.step(app.as_mut(), name, &mut input, 0.033).is_none());
        assert_eq!(shell.owner(), Owner::None);
        assert_eq!(input.platter, before, "{name} reads the platter as before");
        assert!(shell.frame(app.as_mut(), name).is_none());
        assert!(!shell.pointer(app.as_mut(), name, 100.0, 100.0), "{name}'s touches are not the shell's");
        assert!(!app.wide_own_bar());
    }
}

fn ctx() -> crate::app::AppContext {
    crate::registry::manifest_contract_tests::test_context(Arc::new(crate::modbus::ModBus::new()))
}

use crate::ui_kit::pan::{Owner, Pan, PanSettings, WideShell, VIEW_W};

#[test]
fn the_slider_and_the_background_pan_through_the_shells_pointer_path() {
    let mut a = app(&tmp());
    let mut shell = WideShell::new();
    let settle = |shell: &mut WideShell, a: &mut DexedApp| {
        let mut input = Input::default();
        for _ in 0..120 {
            shell.step(a, "Dexed", &mut input, 0.033);
        }
        shell.pan_of(a, "Dexed").unwrap().current_panel()
    };
    // a tap on the name of screen 3 in the bar goes there
    let lx = shell.pan_of(&a, "Dexed").unwrap().label_x(3, 784) as f32 + 8.0;
    shell.pointer_at(&mut a, "Dexed", lx, 428.0, 0.0);
    shell.pointer_at(&mut a, "Dexed", -1.0, -1.0, 0.1);
    assert_eq!(settle(&mut shell, &mut a), 3);
    // a drag of the background: left by a screen's width goes to the next screen, with the controls untouched
    let before = a.edit;
    shell.pointer_at(&mut a, "Dexed", 790.0, 332.0, 1.0);
    for k in 1..=10 {
        shell.pointer_at(&mut a, "Dexed", 790.0 - 72.0 * k as f32, 332.0, 1.0 + 0.1 * k as f64);
    }
    shell.pointer_at(&mut a, "Dexed", -1.0, -1.0, 2.1);
    assert_eq!(a.edit, before, "panning edits nothing");
    assert_eq!(settle(&mut shell, &mut a), 4, "a drag to the left shows the screen on the right");
    // a press on a control is the app's, not a pan
    let w = a.widgets().into_iter().find(|w| w.act == Some(Act::Hear)).or_else(|| a.widgets().into_iter().find(|w| w.act == Some(Act::Theme))).unwrap();
    assert!(shell.pointer_at(&mut a, "Dexed", w.r.center().0, w.r.center().1, 2.0));
    shell.pointer_at(&mut a, "Dexed", -1.0, -1.0, 2.1);
}

#[test]
fn the_pan_settings_have_stable_labels_defaults_and_survive_a_save() {
    let mut a = app(&tmp());
    let labels: Vec<String> = a.instrument_settings().into_iter().map(|s| s.label).collect();
    assert_eq!(a.kit_control_count(), 13, "the pan rows are not kit controls (the pad layers and the routing count 13)");
    assert_eq!(&labels[13..], ["Pan: Turns per panel", "Pan: Direction", "Pan: Momentum", "Pan: Detents"]);
    assert_eq!(a.setting_shapes().len(), labels.len());
    assert_eq!(a.pan, PanSettings::default());
    a.adjust_setting(13, 2);
    a.adjust_setting(14, 1);
    a.adjust_setting(15, -1);
    a.adjust_setting(16, -1);
    let changed = a.pan;
    assert_ne!(changed, PanSettings::default());
    let saved = a.instance_params();
    let mut b = app(&tmp());
    b.restore_params(&saved);
    assert_eq!(b.pan, changed, "the settings round-trip");
    let mut c = app(&tmp());
    c.restore_params(&saved.iter().filter(|p| !p.label.starts_with("Pan: ")).cloned().collect::<Vec<_>>());
    assert_eq!(c.pan, PanSettings::default());
    assert_eq!(a.kit_label(C_MOTION), "Motion");
}

#[test]
fn every_screen_can_be_driven_headless_and_painted_at_rest_and_mid_pan_in_both_themes() {
    let mut a = real_app();
    let mut shell = WideShell::new();
    let mut input = Input::default();
    for dark in [false, true] {
        a.dark = dark;
        for screen in 0..SPEC.count() {
            a.preview_panel(screen);
            let rest = a.slint_extra();
            let crate::app::SlintExtra::Screen(e) = rest else { panic!("the rest picture is a screen") };
            assert_eq!((e.width, e.height), (800, 432));
            let paper = ui::pal(dark).paper;
            let lit = e.frame_rgba.chunks_exact(4).filter(|p| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32 != paper).count();
            assert!(lit > 4000, "screen {screen} rest picture is drawn ({lit})");
            let pan = shell.pan_of(&a, "Dexed").unwrap();
            pan.snap_to_panel(screen, false);
            shell.step(&mut a, "Dexed", &mut input, 0.033);
            let f = shell.frame(&mut a, "Dexed").unwrap();
            assert_eq!(f.frame_rgba.len(), 800 * 432 * 4);
            assert_eq!(shell.pan_of(&a, "Dexed").unwrap().current_panel(), screen);
        }
    }
    let mut pan = Pan::new(&SPEC, VIEW_W);
    for screen in 0..SPEC.count() - 1 {
        pan.snap_to_panel(screen, false);
        pan.grab();
        pan.drag(400.0);
        let e = crate::ui_kit::pan::compose(&mut a, &pan, false);
        assert_eq!(e.frame_rgba.len(), 800 * 432 * 4);
    }
}

#[test]
fn the_keyboard_covers_the_whole_window_and_the_sheet_is_not_modal() {
    let mut a = real_app();
    on_sheet(&mut a);
    assert!(!a.wide_modal());
    a.act(Act::Search);
    assert!(a.wide_modal(), "the keyboard covers the whole window: no bar, no pan");
    let px = a.paint_at(0);
    assert_eq!(px_at(&px, 5, 420), ui::pal(false).paper, "no bar under the keyboard");
    a.act(Act::KeyCancel);
    assert!(!a.wide_modal());
}

#[test]
fn double_tap_defaults_still_reset_the_dials() {
    let mut a = app(&tmp());
    a.kit_set_norm(C_BRIGHT, 1.0);
    a.kit_reset(C_BRIGHT);
    assert_eq!(a.macros.0[0], 0.5);
    a.kit_edit(C_LEVEL, -4);
    a.kit_reset(C_LEVEL);
    assert!((a.level() - 0.8).abs() < 0.01, "the level is back at its default ({})", a.level());
}

#[test]
fn the_spectrum_shows_the_real_voice() {
    // a plain carrier at ratio 2 is one pipe at harmonic 2 (bin 4), red
    let mut v = sine_voice(31, 99, "S");
    v.set(Field::Op(0, OpF::Coarse), 2);
    let s = ui::spectrum(&v, &[true; 6]);
    let top = (0..ui::NB).max_by(|a, b| s[*a].0.total_cmp(&s[*b].0)).unwrap();
    assert_eq!(top, 4);
    assert!(s[4].1 > s[4].0 * 0.99, "a carrier's own partial");
    assert!(s.iter().enumerate().all(|(i, b)| i == 4 || b.0 < 1e-4));
    // an operator switched off leaves the spectrum
    assert!(ui::spectrum(&v, &[false, true, true, true, true, true]).iter().all(|b| b.0 == 0.0));
    // a modulator on algorithm 5 spreads the carrier into sidebands, and more so at a higher level
    let mut m = sine_voice(4, 99, "M");
    m.set(Field::Op(1, OpF::Out), 70);
    m.set(Field::Op(1, OpF::Coarse), 1);
    let low = ui::spectrum(&m, &[true; 6]);
    m.set(Field::Op(1, OpF::Out), 90);
    let high = ui::spectrum(&m, &[true; 6]);
    let width = |s: &[(f32, f32); ui::NB]| s.iter().filter(|b| b.0 > 0.02).count();
    assert!(width(&high) > width(&low), "{} -> {}", width(&low), width(&high));
    assert!((ui::bessel(0, 0.0) - 1.0).abs() < 1e-6 && ui::bessel(1, 0.0).abs() < 1e-6);
    assert!((ui::bessel(1, 1.0) - 0.4400506).abs() < 1e-4);
    assert!((ui::bessel(2, 3.0) - 0.4860913).abs() < 1e-4);
}

/// The picture of every screen is painted in well under a frame on the Mac. This is a measurement, not a limit.
#[test]
#[ignore]
fn paint_time_report() {
    let mut a = real_app();
    let mut shell = WideShell::new();
    let mut input = Input::default();
    for panel in 0..SPEC.count() {
        a.preview_panel(panel);
        shell.pan_of(&a, "Dexed").unwrap().snap_to_panel(panel, false);
        let n = 100;
        let t = std::time::Instant::now();
        for _ in 0..n {
            shell.step(&mut a, "Dexed", &mut input, 0.033);
            std::hint::black_box(shell.frame(&mut a, "Dexed"));
        }
        println!("PAINT screen {panel}: {:.3} ms per frame", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
    }
}

/// Writes a PNG of every screen in both themes (and the sheet) through the shell's own frame: the pictures the
/// reference mock is compared against. `PORTAMAX_PICS=/dir cargo test ... slide_pictures -- --ignored`.
#[test]
#[ignore]
fn slide_pictures() {
    let dir = PathBuf::from(std::env::var("PORTAMAX_PICS").expect("PORTAMAX_PICS"));
    std::fs::create_dir_all(&dir).unwrap();
    let mut a = real_app();
    let mut shell = WideShell::new();
    let mut input = Input::default();
    let save = |name: &str, f: &crate::app::ScreenExtra| {
        let file = std::fs::File::create(dir.join(name)).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), f.width, f.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&f.frame_rgba).unwrap();
    };
    for dark in [false, true] {
        a.dark = dark;
        let th = if dark { "dark" } else { "light" };
        for screen in 0..SPEC.count() {
            a.ui = ui::State::default();
            a.at = screen;
            // something to show: the voice of the category, a lit pipe, a note pressed on HOME
            a.ui.sel = 1;
            a.ui.lit = Tgt::F(Field::Op(1, OpF::Out));
            a.p.pressure.set(0.0);
            shell.pan_of(&a, "Dexed").unwrap().snap_to_panel(screen, false);
            shell.step(&mut a, "Dexed", &mut input, 0.033);
            let f = shell.frame(&mut a, "Dexed").unwrap();
            save(&format!("dexed-{:02}-{}-{th}.png", screen + 1, ui::NAMES[screen].to_lowercase().replace(' ', "-")), &f);
        }
        for (name, setup) in [("level-velocity", (S_LEVEL, 1usize)), ("env-scale", (S_ENV, 1)), ("ratio-fine", (S_RATIO, 1)), ("perform-macros", (S_PERFORM, 1)), ("level-mute", (S_LEVEL, 3))] {
            a.ui = ui::State::default();
            a.ui.page[setup.0] = setup.1;
            a.at = setup.0;
            shell.pan_of(&a, "Dexed").unwrap().snap_to_panel(setup.0, false);
            let f = shell.frame(&mut a, "Dexed").unwrap();
            save(&format!("dexed-x-{name}-{th}.png"), &f);
        }
        a.ui = ui::State::default();
        on_sheet(&mut a);
        shell.pan_of(&a, "Dexed").unwrap().snap_to_panel(S_VOICES, false);
        save(&format!("dexed-x-sheet-{th}.png"), &shell.frame(&mut a, "Dexed").unwrap());
        a.ui.kb = Some(Kb::Search);
        save(&format!("dexed-x-keyboard-{th}.png"), &shell.frame(&mut a, "Dexed").unwrap());
        a.ui = ui::State::default();
    }
}

// ---------------------------------------------------------------------------------------------------- the sound, bit for bit

/// FNV-1a over the bits of every sample.
fn fnv(x: &[f32], mut h: u64) -> u64 {
    for v in x {
        for b in v.to_bits().to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

/// The same fixed patches played through the engine: the hash is the one the code before the wide canvas produced
/// (computed on main 75ac412 with this same function), so the layout work did not touch the sound.
#[test]
fn the_sound_is_bit_exact_with_the_code_before_the_wide_canvas() {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for alg in [0, 4, 11, 21, 31] {
        let mut v = sine_voice(alg, 99, "HASH");
        for op in 1..6u8 {
            v.set(Field::Op(op, OpF::Out), 70 - op as i32 * 6);
            v.set(Field::Op(op, OpF::Coarse), 1 + op as i32 % 3);
            v.set(Field::Op(op, OpF::Fine), 7 * op as i32);
        }
        v.set(Field::G(GlobF::Feedback), 5);
        let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
        let mut a = app(&dir);
        let mut p = a.audio_processor().unwrap();
        key(&mut a, 60, true);
        key(&mut a, 67, true);
        h = fnv(&render(&mut p, 24), h);
        a.edit_field(Field::Op(0, OpF::Out), 60);
        a.set_macro(0, 0.9);
        h = fnv(&render(&mut p, 12), h);
    }
    println!("SOUND HASH {h:#018x}");
    assert_eq!(h, SOUND_HASH, "the rendered sound changed");
}

/// The envelope graph's diagonals are anti-aliased: a slanted segment leaves pixels that are neither the fill nor the
/// background, and the area well below the edge is the flat fill colour.
#[test]
fn envelope_edges_are_anti_aliased() {
    use crate::apps::pedalboard::canvas::Canvas;
    let r = ui::Rect::new(0, 0, 300, 200);
    let geo = ui::EnvGeo::new(r);
    let p = ui::pal(false);
    let mut c = Canvas::new(300, 200);
    c.fill(p.paper);
    // a slow attack up to level 99 then a slow decay: two long diagonals
    ui::draw_eg(&mut c, &p, &geo, [40, 40, 40, 40], [99, 60, 30, 0], p.blue, 8.0, r);
    let pts = geo.points([40, 40, 40, 40], [99, 60, 30, 0]);
    let (x0, x1) = (pts[0].0 as i32 + 4, pts[1].0 as i32 - 12);
    let mut mid = 0;
    let mut cols = 0;
    for x in x0..x1 {
        let mut n = 0;
        for y in 0..200 {
            let px = c.get(x, y);
            if px != p.paper && px != p.blue && px != p.hair {
                n += 1;
            }
        }
        if n >= 2 {
            cols += 1;
        }
        mid += n;
    }
    assert!(mid > (x1 - x0) as usize * 1 && cols as i32 > (x1 - x0) / 2, "no intermediate-coverage pixels along the diagonal ({mid}, {cols})");
    // deep inside the area under the curve it is the flat fill
    let (xm, yb) = (pts[1].0 as i32 + 10, geo.bot as i32 - 3);
    assert_eq!(c.get(xm, yb), p.blue);
}

const SOUND_HASH: u64 = 0xefd7_caf8_85c3_acc1;
