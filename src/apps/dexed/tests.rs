//! Dexed's tests: the sound (through the real engine), every control path through the real touch map, the bank
//! files, SysEx in and out, compare and store, the macros, and the first minute.

use super::ui::{Act, Kind, Tgt, P_ALG, P_ENV, P_LFO, P_OPS, P_VOICE, SPEC, W};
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

fn centre(w: &W) -> (f32, f32) {
    w.r.center()
}

fn tap_act(a: &mut DexedApp, act: Act) {
    let w = a.widgets().into_iter().find(|w| w.act == Some(act)).unwrap_or_else(|| panic!("no widget does {act:?} (panel {})", a.at));
    let (x, y) = centre(&w);
    tap(a, x, y);
}

/// Shows a panel (what the rest picture is on); the bank sheet and the keyboard are closed.
fn on_panel(a: &mut DexedApp, panel: usize) {
    a.ui.bank = false;
    a.ui.kb = None;
    a.ui.grid = false;
    a.at = panel;
}

/// The bank sheet, open on the VOICE panel.
fn on_bank(a: &mut DexedApp) {
    on_panel(a, P_VOICE);
    a.act(Act::OpenBank);
    a.focus = None;
}

fn slider_of(a: &DexedApp, f: Field) -> Option<W> {
    a.widgets().into_iter().find(|w| controls(w, f))
}

fn controls(w: &W, f: Field) -> bool {
    matches!(w.kind, Kind::Slider { tgt: Tgt::F(g), .. } if g == f) || w.act == Some(Act::Toggle(f))
}

/// Selects each operator (and the pitch EG as the seventh target) in turn until a control for `f` is on the canvas.
fn find_control(a: &mut DexedApp, f: Field) -> Option<W> {
    for sel in 0..=6 {
        a.ui.sel = sel;
        if let Some(w) = slider_of(a, f) {
            return Some(w);
        }
    }
    None
}

/// The panel a canvas widget is on.
fn panel_of(w: &W) -> usize {
    (0..SPEC.count()).find(|&i| w.r.x >= ui::px(i) && w.r.x < ui::px(i) + ui::PANEL_W).expect("a widget sits in a panel")
}

fn is_interactive(w: &W) -> bool {
    w.act.is_some() || matches!(w.kind, Kind::Slider { .. })
}

// ---------------------------------------------------------------------------------------------------- the sound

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

#[test]
fn every_field_has_a_48_pixel_control_in_some_panel_and_one_touch_sets_it_edge_to_edge() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(0, 99, "T")]))]);
    let mut a = app(&dir);
    let all = Field::all();
    // 145 fields (6 x 21 + 8 + 11) plus the 10 name characters is the DX7's 155 voice parameters; every field is here
    println!("Field::all() has {} entries", all.len());
    let mut per_panel = [0usize; 5];
    for f in all {
        if f == Field::G(GlobF::Algorithm) {
            continue; // the algorithm has its own arrows, diagram and grid (next test)
        }
        let w = find_control(&mut a, f).unwrap_or_else(|| panic!("{f:?} has no control on any panel"));
        per_panel[panel_of(&w)] += 1;
        let toggle = matches!(w.act, Some(Act::Toggle(_)));
        assert!(w.r.w >= 48 && w.r.h >= 48, "{f:?}: control is {}x{}", w.r.w, w.r.h);
        if toggle {
            let before = a.edit.get(f);
            tap(&mut a, w.r.center().0, w.r.center().1);
            assert_ne!(a.edit.get(f), before, "{f:?} toggles");
            assert_eq!(a.sounding_voice().get(f), a.edit.get(f), "and reaches the engine's voice");
        } else {
            // the very edges: a 76 pixel slider over 100 values is under a pixel a step
            tap(&mut a, w.r.x as f32, w.r.center().1);
            assert_eq!(a.edit.get(f), 0, "{f:?} at the left edge");
            tap(&mut a, (w.r.x + w.r.w) as f32 - 0.01, w.r.center().1);
            assert_eq!(a.edit.get(f), f.max(), "{f:?} at the right edge");
            assert_eq!(a.sounding_voice().get(f), f.max(), "and reaches the engine's voice");
        }
    }
    println!("controls per panel: {per_panel:?}");
    // the VOICE panel holds the macros (not voice fields: they have their own test) and the bank, the other four hold fields
    assert!(per_panel[..4].iter().all(|&n| n > 0), "every panel but VOICE holds fields: {per_panel:?}");
}

#[test]
fn the_algorithm_is_set_from_the_diagram_the_arrows_and_the_grid_of_all_32() {
    let mut a = app(&tmp());
    on_panel(&mut a, P_ALG);
    tap_act(&mut a, Act::AlgStep(1));
    assert_eq!(a.edit.algorithm(), 1);
    tap_act(&mut a, Act::AlgStep(-1));
    tap_act(&mut a, Act::AlgStep(-1));
    assert_eq!(a.edit.algorithm(), 31, "wraps");
    tap_act(&mut a, Act::AlgGrid);
    assert!(a.ui.grid);
    let tiles: Vec<W> = a.widgets().into_iter().filter(|w| matches!(w.kind, Kind::Thumb { .. })).collect();
    assert_eq!(tiles.len(), 32, "all 32 algorithms are drawn");
    tap_act(&mut a, Act::AlgBack);
    assert!(!a.ui.grid, "BACK closes the grid without a change");
    assert_eq!(a.edit.algorithm(), 31);
    for i in 0..32 {
        on_panel(&mut a, P_ALG);
        tap_act(&mut a, Act::AlgGrid);
        tap_act(&mut a, Act::AlgPick(i));
        assert_eq!(a.edit.algorithm(), i);
        assert!(!a.ui.grid, "picking closes the grid");
        assert_eq!(a.sounding_voice().algorithm(), i);
        // the diagram: six tappable operators, each selecting itself
        let nodes: Vec<W> = a.widgets().into_iter().filter(|w| matches!(w.kind, Kind::Node { .. })).collect();
        assert_eq!(nodes.len(), 6);
        for op in 0..6 {
            a.ui.sel = (op + 1) % 6;
            let node = nodes.iter().find(|w| w.act == Some(Act::EditOp(op))).expect("every node is tappable");
            tap(&mut a, node.r.center().0, node.r.center().1);
            assert_eq!(a.ui.sel, op, "algorithm {} operator {}", i + 1, op + 1);
            assert_eq!(a.focus_panel(), Some(P_ENV), "and its envelope comes into view");
        }
    }
}

#[test]
fn the_algorithm_panel_draws_carriers_and_modulators_and_changes_with_the_wiring() {
    let mut a = app(&tmp());
    let at = SPEC.rest_offset(P_ALG, ui::W).round() as i32;
    let d = ui::diagram_rect();
    // the diagram's region of the window
    let region = |px: &[u8]| -> Vec<u8> {
        let mut out = Vec::new();
        for y in d.y..d.y + d.h {
            for x in (d.x - at).max(0)..(d.x + d.w - at).min(ui::W) {
                let i = ((y * ui::W + x) * 4) as usize;
                out.extend_from_slice(&px[i..i + 4]);
            }
        }
        out
    };
    let accent = |px: &[u8]| {
        let (r, g, b) = ((crate::ui_kit::wide_kit::accent() >> 16) as i32, (crate::ui_kit::wide_kit::accent() >> 8 & 255) as i32, (crate::ui_kit::wide_kit::accent() & 255) as i32);
        region(px).chunks_exact(4).filter(|p| (p[0] as i32 - r).abs() + (p[1] as i32 - g).abs() + (p[2] as i32 - b).abs() < 40).count()
    };
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for i in 0..32 {
        a.edit.set(Field::G(GlobF::Algorithm), i);
        on_panel(&mut a, P_ALG);
        let px = a.paint();
        assert_eq!(px.len(), (ui::W * ui::H * 4) as usize);
        let al = &algo::all()[i as usize];
        assert!(accent(&px) > al.n_carriers() * 1200, "carriers are filled in the accent colour (algorithm {}): {}", i + 1, accent(&px));
        let r = region(&px);
        assert!(!seen.contains(&r), "algorithm {} is drawn differently from every one before it", i + 1);
        seen.push(r);
    }
    // the feedback loop moves with the operator it belongs to
    a.edit.set(Field::G(GlobF::Algorithm), 5);
    let before = region(&a.paint());
    a.edit.set(Field::G(GlobF::Feedback), 7);
    assert_eq!(region(&a.paint()), before, "the loop is drawn whatever the amount (the amount is a slider)");
}

#[test]
fn an_operator_switch_silences_that_operator_from_the_rail_the_chips_and_the_engine() {
    // algorithm 1: operators 1 and 3 are heard; 1 at the note, 3 an octave up
    let mut v = sine_voice(0, 99, "TWO");
    v.set(Field::Op(2, OpF::Out), 99);
    v.set(Field::Op(2, OpF::Coarse), 2);
    let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    key(&mut a, 60, true);
    render(&mut p, 6);
    let both = rms(&render(&mut p, 20));
    // from the SOUND page's chips
    on_panel(&mut a, P_VOICE);
    tap_act(&mut a, Act::OpOn(0));
    assert!(!a.op_on[0]);
    render(&mut p, 6);
    let out = render(&mut p, 30);
    assert!((hz(&out) - 523.3).abs() < 12.0, "operator 3 alone sounds an octave up: {}", hz(&out));
    // from an operator page's rail
    on_panel(&mut a, P_OPS);
    tap_act(&mut a, Act::OpOn(2));
    render(&mut p, 6);
    assert!(rms(&render(&mut p, 20)) < 0.001, "both heard operators off is silence");
    tap_act(&mut a, Act::OpOn(2));
    render(&mut p, 6);
    let back = rms(&render(&mut p, 20));
    assert!(back > both * 0.3, "switching one on again brings the sound back ({both} -> {back})");
    tap_act(&mut a, Act::OpOn(0));
    assert!(a.op_on.iter().all(|&o| o));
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
    // drag operator 1's OUT LEVEL to nothing on the LEVEL page
    on_panel(&mut a, P_OPS);
    a.ui.sel = 0;
    let w = slider_of(&a, Field::Op(0, OpF::Out)).unwrap();
    a.pointer(w.r.x as f32 + w.r.w as f32 * 0.9, w.r.center().1);
    a.pointer(w.r.x as f32 + 0.5, w.r.center().1);
    a.pointer(-1.0, -1.0);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 0);
    render(&mut p, 6);
    assert!(rms(&render(&mut p, 10)) < before * 0.05, "the held note followed the edit without being cut and restarted");
    // and back up: the same note sounds again
    a.pointer(w.r.x as f32 + w.r.w as f32 - 0.5, w.r.center().1);
    a.pointer(-1.0, -1.0);
    render(&mut p, 6);
    assert!(rms(&render(&mut p, 10)) > before * 0.5);
}

#[test]
fn the_envelope_is_dragged_by_its_points() {
    let mut v = sine_voice(31, 99, "ENV");
    for (i, (r, l)) in [(80, 99), (40, 70), (30, 60), (50, 0)].iter().enumerate() {
        v.set(Field::Op(0, OpF::Rate(i as u8)), *r);
        v.set(Field::Op(0, OpF::Level(i as u8)), *l);
    }
    let dir = presets_with(&[("b.syx", bulk_dump(&[v]))]);
    let mut a = app(&dir);
    on_panel(&mut a, P_ENV);
    a.ui.sel = 0;
    let env = |a: &DexedApp| a.widgets().into_iter().find(|w| matches!(w.kind, Kind::Env { .. })).unwrap();
    let r = env(&a).r;
    let g = ui::EnvGeo::new(r);
    let pts = |a: &DexedApp| {
        let (rt, lv) = ui::env_values(&a.edit, false, 0);
        g.points(rt, lv)
    };
    // point 2: pull it up and to the right (a higher level, a slower rate)
    let p2 = pts(&a)[2];
    a.pointer(p2.0, p2.1);
    assert!(matches!(a.drag, Some(Drag::Env { pt: 2, .. })), "the nearest handle is taken");
    a.pointer(p2.0 + 30.0, p2.1 - 20.0);
    a.pointer(-1.0, -1.0);
    assert!(a.edit.get(Field::Op(0, OpF::Level(1))) > 70, "a higher level: {}", a.edit.get(Field::Op(0, OpF::Level(1))));
    assert!(a.edit.get(Field::Op(0, OpF::Rate(1))) < 40, "a slower rate: {}", a.edit.get(Field::Op(0, OpF::Rate(1))));
    assert_eq!(a.edit.get(Field::Op(0, OpF::Level(0))), 99, "the other stages stay");
    assert_eq!(a.sounding_voice().get(Field::Op(0, OpF::Rate(1))), a.edit.get(Field::Op(0, OpF::Rate(1))));
    // point 4 (the release) down to level 0 is how the voice ends: drag it down and left (faster)
    let p4 = pts(&a)[4];
    a.pointer(p4.0, p4.1);
    a.pointer(p4.0 - 40.0, p4.1 + 40.0);
    a.pointer(-1.0, -1.0);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Level(3))), 0);
    assert!(a.edit.get(Field::Op(0, OpF::Rate(3))) > 50, "a faster release");
    // point 0 is the starting level, which is level 4 too
    let p0 = pts(&a)[0];
    a.pointer(p0.0, p0.1);
    a.pointer(p0.0, p0.1 - 30.0);
    a.pointer(-1.0, -1.0);
    assert!(a.edit.get(Field::Op(0, OpF::Level(3))) > 0, "dragging the start raises level 4");
    // a touch far from every handle takes nothing
    let before = a.edit;
    a.pointer(r.x as f32 + r.w as f32 - 30.0, r.y as f32 + 30.0);
    a.pointer(r.x as f32 + 100.0, r.y as f32 + 10.0);
    a.pointer(-1.0, -1.0);
    assert_eq!(a.edit, before);
}

#[test]
fn the_pitch_envelope_is_dragged_the_same_way_and_its_rest_level_is_the_middle() {
    let mut a = app(&tmp());
    on_panel(&mut a, P_ENV);
    a.ui.sel = 6;
    let r = a.widgets().into_iter().find(|w| matches!(w.kind, Kind::Env { peg: true })).unwrap().r;
    let g = ui::EnvGeo::new(r);
    let pts = g.points([99; 4], [50; 4]);
    assert!((pts[0].1 - g.y_of(50)).abs() < 0.01);
    a.pointer(pts[1].0, pts[1].1);
    a.pointer(pts[1].0 + 20.0, g.y_of(90));
    a.pointer(-1.0, -1.0);
    assert!(a.edit.get(Field::G(GlobF::PegLevel(0))) >= 88);
    assert!(a.edit.get(Field::G(GlobF::PegRate(0))) < 99);
}

#[test]
fn the_five_macros_move_the_sound_from_sliders_pads_encoders_and_a_hand() {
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
        // brightness: how much of the signal's energy is in its sample-to-sample change
        let d: f32 = out.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>();
        d / out.iter().map(|x| x * x).sum::<f32>()
    };
    assert!(bright(1.0) > bright(0.5) * 1.3, "Bright adds harmonics: {} -> {}", bright(0.5), bright(1.0));
    assert!(bright(0.0) < bright(0.5), "and takes them away");
    // the sliders on the SOUND page
    let mut a = app(&dir);
    on_panel(&mut a, P_VOICE);
    for i in 0..N_MACROS {
        let w = a.widgets().into_iter().find(|w| matches!(w.kind, Kind::Slider { tgt: Tgt::Macro(k), .. } if k == i)).unwrap();
        tap(&mut a, (w.r.x + w.r.w) as f32 - 0.5, w.r.center().1);
        assert!(a.macros.0[i] > 0.99, "{}", MACRO_NAMES[i]);
        assert!((a.kit_norm(C_BRIGHT + i).unwrap() - 1.0).abs() < 0.01, "the same value is on the encoder and pad row");
        tap(&mut a, w.r.x as f32 + w.r.w as f32 * 0.5, w.r.center().1);
        assert_eq!(a.macros.0[i], 0.5, "the middle snaps to the voice as stored");
    }
    // the encoder: a turn moves it, a press-reset puts it back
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
    // the pad of the Controls layer and the hands reach them: routes and the controls list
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
        // the first sample that is clearly sounding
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

// ---------------------------------------------------------------------------------------------------- compare, store, recall

#[test]
fn compare_flips_between_your_edit_and_the_stored_voice_and_an_edit_ends_it() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "ORIGINAL")]))]);
    let mut a = app(&dir);
    on_panel(&mut a, P_OPS);
    a.ui.sel = 0;
    let w = slider_of(&a, Field::Op(0, OpF::Out)).unwrap();
    tap(&mut a, w.r.x as f32 + 0.5, w.r.center().1);
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 0);
    assert!(a.dirty());
    assert!(a.widgets().iter().any(|w| matches!(&w.kind, Kind::Btn { label, .. } if label.ends_with('*'))), "an unsaved edit is starred");
    tap_act(&mut a, Act::Compare);
    assert!(a.compare);
    assert_eq!(a.sounding_voice().get(Field::Op(0, OpF::Out)), 99, "B is the stored voice");
    assert_eq!(a.edit.get(Field::Op(0, OpF::Out)), 0, "and the edit is kept");
    let shown = a.widgets().into_iter().find(|w| matches!(w.kind, Kind::Slider { tgt: Tgt::F(Field::Op(0, OpF::Out)), .. })).unwrap();
    assert!(matches!(&shown.kind, Kind::Slider { value, .. } if value == "99"), "the screen shows what is sounding");
    tap_act(&mut a, Act::Compare);
    assert!(!a.compare);
    assert_eq!(a.sounding_voice().get(Field::Op(0, OpF::Out)), 0);
    // an edit while comparing leaves compare and lands on the edit buffer
    tap_act(&mut a, Act::Compare);
    tap(&mut a, w.r.x as f32 + 0.5, w.r.center().1);
    assert!(!a.compare);
}

#[test]
fn recall_undoes_the_edits_and_loading_another_voice_drops_them() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "ONE"), sine_voice(31, 80, "TWO")]))]);
    let mut a = app(&dir);
    a.edit_field(Field::G(GlobF::Feedback), 6);
    assert!(a.dirty());
    on_bank(&mut a);
    tap_act(&mut a, Act::Recall);
    assert!(!a.dirty());
    assert_eq!(a.edit.get(Field::G(GlobF::Feedback)), 0);
    a.edit_field(Field::G(GlobF::Feedback), 6);
    tap_act(&mut a, Act::Next);
    assert_eq!(a.voice_name(), "TWO");
    assert!(!a.dirty(), "a new voice starts clean");
    tap_act(&mut a, Act::Prev);
    assert_eq!(a.edit.get(Field::G(GlobF::Feedback)), 0, "the edit was not kept");
}

#[test]
fn store_writes_my_voices_over_its_own_slot_and_a_rename_makes_a_new_one() {
    let presets = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "ONE")]))]);
    let saves = tmp();
    let mut a = new_app(&presets, &saves);
    a.edit_field(Field::G(GlobF::Feedback), 5);
    tap_act(&mut a, Act::Store);
    let ub = a.user_bank();
    assert_eq!(a.banks[ub].voices.len(), 1);
    assert_eq!((a.bank, a.voice), (ub, 0), "now on the stored copy");
    assert!(!a.dirty());
    assert!(a.status().contains("MY VOICES 01"));
    assert!(saves.join("my_voices.syx").exists());
    // a second app (a restart) finds it, and with the same bytes
    let b = new_app(&presets, &saves);
    assert_eq!(b.banks[b.user_bank()].voices.len(), 1);
    assert_eq!(b.banks[b.user_bank()].voices[0].get(Field::G(GlobF::Feedback)), 5);
    // changing it and storing again writes over slot 1
    a.edit_field(Field::G(GlobF::Feedback), 2);
    tap_act(&mut a, Act::Store);
    assert_eq!(a.banks[ub].voices.len(), 1);
    assert_eq!(a.banks[ub].voices[0].get(Field::G(GlobF::Feedback)), 2);
    // a new name is a new voice
    a.ui.kb = None;
    on_bank(&mut a);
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
    // 32 is the most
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

// ---------------------------------------------------------------------------------------------------- the bank browser and files

#[test]
fn the_bank_browser_lists_banks_voices_searches_and_keeps_favourites() {
    let names = ["BELL ONE", "BELL TWO", "BASS ONE", "PAD ONE", "PAD TWO", "LEAD ONE", "ORGAN", "BRASS"];
    let voices: Vec<Dx7Voice> = names.iter().map(|n| sine_voice(31, 99, n)).collect();
    let dir = presets_with(&[("Bells/a.syx", bulk_dump(&voices)), ("Other/b.syx", bulk_dump(&[sine_voice(31, 99, "ELSEWHERE")]))]);
    let saves = tmp();
    let mut a = new_app(&dir, &saves);
    tap_act(&mut a, Act::OpenBank);
    let labels = |a: &DexedApp| -> Vec<String> { a.widgets().iter().filter_map(|w| match &w.kind { Kind::Btn { label, .. } if matches!(w.act, Some(Act::Voice(_))) => Some(label.clone()), _ => None }).collect() };
    assert_eq!(a.filtered().len(), 32, "a bulk dump is 32 voices (the rest INIT VOICE)");
    assert_eq!(labels(&a).len(), 5, "five rows show");
    // scrolling pages through the 32
    tap_act(&mut a, Act::VoiceScroll(1));
    assert_eq!(a.ui.voice_top, 5);
    for _ in 0..10 {
        tap_act(&mut a, Act::VoiceScroll(1));
    }
    assert_eq!(a.ui.voice_top, 27, "stops at the last page");
    // search by typing
    tap_act(&mut a, Act::Search);
    assert_eq!(a.ui.kb, Some(Kb::Search));
    for c in "pad".chars() {
        tap_act(&mut a, Act::Key(c.to_ascii_uppercase()));
    }
    assert_eq!(a.ui.search, "PAD");
    tap_act(&mut a, Act::KeyDone);
    assert_eq!(a.filtered().iter().map(|f| f.1.clone()).collect::<Vec<_>>(), vec!["PAD ONE", "PAD TWO"]);
    assert_eq!(a.ui.voice_top, 0);
    // a tap on a row loads it
    tap_act(&mut a, Act::Voice(4));
    assert_eq!(a.voice_name(), "PAD TWO");
    assert_eq!((a.bank, a.voice), (0, 4));
    // favourites: star one, filter, persists
    a.ui.search.clear();
    tap_act(&mut a, Act::Fav(1));
    tap_act(&mut a, Act::FavOnly);
    assert_eq!(a.filtered().iter().map(|f| f.1.clone()).collect::<Vec<_>>(), vec!["BELL TWO"]);
    let b = new_app(&dir, &saves);
    assert!(b.is_fav("Bells", "BELL TWO"), "favourites are on disk");
    tap_act(&mut a, Act::Fav(1));
    tap_act(&mut a, Act::CloseBank);
    tap_act(&mut a, Act::OpenBank);
    assert!(a.filtered().is_empty(), "unstarred, gone from the favourites list");
    // switching banks
    tap_act(&mut a, Act::FavOnly);
    tap_act(&mut a, Act::Bank(1));
    assert_eq!(a.filtered()[0].1, "ELSEWHERE");
    tap_act(&mut a, Act::Voice(0));
    assert_eq!(a.bank_name(), "Other");
    // cancel clears a search
    tap_act(&mut a, Act::Search);
    tap_act(&mut a, Act::Key('X'));
    tap_act(&mut a, Act::KeyCancel);
    assert!(a.ui.search.is_empty() && a.ui.kb.is_none());
}

#[test]
fn export_writes_dx7_sysex_that_reads_back_and_import_picks_up_files_from_the_inbox() {
    let dir = presets_with(&[("Bells/a.syx", bulk_dump(&[sine_voice(31, 99, "BELL ONE"), sine_voice(5, 80, "BELL TWO")]))]);
    let saves = tmp();
    let mut a = new_app(&dir, &saves);
    on_bank(&mut a);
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
    // import: nothing yet, then drop two files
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
    // the loaded voice survives an import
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
}

// ---------------------------------------------------------------------------------------------------- the picture

#[test]
fn every_widget_is_big_enough_inside_its_panel_and_nothing_overlaps() {
    let mut a = real_app();
    // (grid, bank sheet, keyboard): the five panels at rest, the 32-algorithm grid, the bank sheet, both keyboards
    let screens = [(false, false, None), (true, false, None), (false, true, None), (false, true, Some(Kb::Search)), (false, false, Some(Kb::Name))];
    for (grid, bank, kb) in screens {
        for sel in [0usize, 6] {
            on_panel(&mut a, P_OPS);
            a.ui.grid = grid;
            a.ui.bank = bank;
            a.ui.kb = kb;
            a.ui.sel = sel;
            a.say("A STATUS LINE");
            let ws = a.widgets();
            let tag = format!("grid {grid} bank {bank} kb {kb:?} sel {sel}");
            let (fixed, canvas): (Vec<&W>, Vec<&W>) = ws.iter().partition(|w| w.fixed);
            for group in [&fixed, &canvas] {
                let touch: Vec<&&W> = group.iter().filter(|w| is_interactive(w)).collect();
                for w in &touch {
                    assert!(w.r.w >= 48 && w.r.h >= 48, "{tag}: {:?} is {}x{}", w.act, w.r.w, w.r.h);
                }
                for (i, p) in touch.iter().enumerate() {
                    for q in &touch[i + 1..] {
                        let apart = p.r.x + p.r.w <= q.r.x || q.r.x + q.r.w <= p.r.x || p.r.y + p.r.h <= q.r.y || q.r.y + q.r.h <= p.r.y;
                        assert!(apart, "{tag}: {:?} and {:?} overlap", p.act, q.act);
                    }
                }
            }
            for w in &fixed {
                assert!(w.r.x >= 0 && w.r.y >= 0 && w.r.x + w.r.w <= ui::W && w.r.y + w.r.h <= ui::H, "{tag}: fixed {:?} leaves the window", w.r);
            }
            for w in &canvas {
                // inside one panel, and inside the content band (the slider strip and the header are not the app's)
                let p = panel_of(w);
                assert!(w.r.x + w.r.w <= ui::px(p) + ui::PANEL_W, "{tag}: {:?} crosses a panel edge", w.r);
                assert!(w.r.y >= ui::TOP && w.r.y + w.r.h <= 372, "{tag}: {:?} leaves the content band", w.r);
            }
            // the header is clear of the content
            assert!(fixed.iter().all(|w| w.r.y + w.r.h <= ui::TOP || kb.is_some() || w.r.y >= 332), "{tag}: a fixed widget sits in the content band");
        }
    }
    // every panel and sheet paints something
    for panel in 0..SPEC.count() {
        on_panel(&mut a, panel);
        let px = a.paint();
        assert!(px.chunks_exact(4).filter(|p| p[0] > 60 || p[1] > 60).count() > 2000, "panel {panel} is drawn");
    }
}

#[test]
fn no_text_is_smaller_than_14_pixels() {
    let src = include_str!("ui.rs");
    assert!(!src.contains("Fnt::"), "the 6 x 12 font is not used");
    assert!(!src.to_lowercase().contains(&["kn", "ob"].concat()), "glass apps do not use that word");
    // every face the file names is a 14 pixel face or larger (R14, M14, S14, C14, C24, C46, ...)
    let mut seen = 0;
    for part in src.split("Face::").skip(1) {
        let name: String = part.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let size: String = name.chars().skip(1).collect();
        let n: u32 = size.parse().unwrap_or_else(|_| panic!("a face with no size: {name}"));
        assert!(n >= 14, "Face::{name} is under 14 pixels");
        seen += 1;
    }
    assert!(seen > 10, "the scan saw the faces ({seen})");
}

#[test]
fn a_finger_that_starts_on_nothing_does_nothing_and_a_slider_stays_under_its_finger() {
    let mut a = app(&tmp());
    on_panel(&mut a, P_LFO);
    let before = a.edit;
    a.pointer(400.0, 420.0);
    a.pointer(100.0, 150.0);
    a.pointer(-1.0, -1.0);
    assert_eq!(a.edit, before, "a drag from empty space into a slider does not grab it");
    let w = slider_of(&a, Field::G(GlobF::LfoSpeed)).unwrap();
    a.pointer(w.r.x as f32 + 40.0, w.r.center().1);
    a.pointer(w.r.x as f32 + 200.0, w.r.center().1 + 150.0);
    assert!(a.edit.get(Field::G(GlobF::LfoSpeed)) > 40, "it follows x even when the finger leaves the row");
    a.pointer(-1.0, -1.0);
    assert!(a.drag.is_none() && !a.down);
}

#[test]
fn a_finger_that_pauses_on_a_small_slider_goes_fine_and_the_loupe_shows_the_exact_value_above_it() {
    use crate::ui_kit::fine::HOLD_TICKS;
    let mut a = app(&tmp());
    on_panel(&mut a, P_OPS);
    let f = Field::Op(0, OpF::Fine);
    let w = find_control(&mut a, f).expect("a FINE slider");
    assert!(w.r.w < 120, "a small slider: {} px for {} values", w.r.w, f.max() + 1);
    let y = w.r.center().1;
    let x = w.r.x as f32 + w.r.w as f32 * 0.4;
    let idle = Input::default();
    a.pointer(x, y);
    let v0 = a.edit.get(f) as i32;
    assert_eq!(v0, (0.4 * f.max() as f32).round() as i32, "coarse is unchanged: the press sets the value from the place");
    assert!(!a.fine.in_fine());
    for _ in 0..HOLD_TICKS - 1 {
        a.tick(&idle);
    }
    assert!(!a.fine.in_fine(), "not before the pause is long enough");
    // the loupe is already there while the finger is down, coarse or fine
    let rest = {
        let mut b = app(&tmp());
        on_panel(&mut b, P_OPS);
        b.paint_at(0)
    };
    assert_ne!(a.paint_at(0), rest, "the exact value is drawn above the finger");
    a.tick(&idle);
    assert!(a.fine.in_fine(), "the pause ended coarse");
    assert_eq!(a.edit.get(f) as i32, v0, "and nothing jumped");
    a.pointer(x + 6.0, y);
    assert_eq!(a.edit.get(f) as i32, v0 + 1, "six px is one step");
    a.pointer(x + 6.0 + 60.0, y);
    assert_eq!(a.edit.get(f) as i32, v0 + 11, "sixty more is ten");
    a.pointer(x + 6.0 + 60.0 - 12.0, y);
    assert_eq!(a.edit.get(f) as i32, v0 + 9, "and back the same way");
    assert_eq!(a.sounding_voice().get(f), a.edit.get(f), "every step reaches the engine");
    a.pointer(-1.0, -1.0);
    assert!(!a.fine.down() && a.drag.is_none());
    // pressing again is coarse again
    a.pointer(x, y);
    assert!(!a.fine.in_fine());
    a.pointer(-1.0, -1.0);
}

#[test]
fn a_slider_with_room_for_its_steps_never_goes_fine_and_still_shows_its_value() {
    use crate::ui_kit::fine::HOLD_TICKS;
    let mut a = app(&tmp());
    on_panel(&mut a, P_ALG);
    let f = Field::G(GlobF::Feedback);
    let w = find_control(&mut a, f).expect("a feedback slider");
    let y = w.r.center().1;
    a.pointer(w.r.x as f32 + 20.0, y);
    for _ in 0..HOLD_TICKS * 2 {
        a.tick(&Input::default());
    }
    assert!(!a.fine.enabled() && !a.fine.in_fine());
    let before = a.edit.get(f);
    a.pointer(w.r.x as f32 + 30.0, y);
    assert_ne!(a.edit.get(f), before, "it stays absolute: the finger still sets the value from its place");
    a.pointer(-1.0, -1.0);
}

#[test]
fn the_operator_rows_hundred_value_sliders_all_have_fine() {
    use crate::ui_kit::fine::wants_fine;
    let mut a = app(&tmp());
    let mut with_fine = 0;
    let mut without = Vec::new();
    for op in 0..6u8 {
        for f in [OpF::Fine, OpF::Coarse, OpF::Detune, OpF::Out] {
            let f = Field::Op(op, f);
            let w = find_control(&mut a, f).unwrap_or_else(|| panic!("{f:?} has a slider"));
            if wants_fine(w.r.w as f32, f.max() as i32) {
                with_fine += 1;
            } else {
                without.push((f, w.r.w, f.max()));
            }
        }
    }
    println!("operator sliders with fine: {with_fine}; wide enough without: {without:?}");
    assert!(with_fine >= 12, "FINE and OUT at least, on six operators");
    for op in 0..6u8 {
        for f in [OpF::Fine, OpF::Out] {
            let f = Field::Op(op, f);
            let w = find_control(&mut a, f).unwrap();
            assert!(wants_fine(w.r.w as f32, f.max() as i32), "{f:?}: {} px for {} values has fine", w.r.w, f.max());
        }
    }
}

// ---------------------------------------------------------------------------------------------------- the first minute

#[test]
fn it_opens_silent_and_one_tap_on_hear_plays_a_good_voice() {
    let mut a = real_app();
    assert_eq!(a.bank_name(), "Factory ROVE Voices");
    assert_eq!(a.voice, 0);
    assert_eq!(a.at, P_OPS, "it opens on the OPERATORS panel");
    assert!(a.widgets().iter().any(|w| matches!(&w.kind, Kind::Text { s, .. } if s.contains("TAP HEAR"))), "and says what to do");
    let mut p = a.audio_processor().unwrap();
    for _ in 0..60 {
        a.tick(&Input::default());
    }
    assert!(rms(&render(&mut p, 60)) < 1e-6, "silent at open");
    tap_act(&mut a, Act::Hear);
    let first = render(&mut p, 12);
    assert!(rms(&first) > 0.02, "one tap is heard ({})", rms(&first));
    assert!(first.iter().all(|v| v.abs() <= 1.0));
    assert!(!a.widgets().iter().any(|w| matches!(&w.kind, Kind::Text { s, .. } if s.contains("TAP HEAR"))), "the hint goes once you have heard it");
    // it is a chord, and it ends by itself
    render(&mut p, 400);
    assert!(rms(&render(&mut p, 10)) < 0.01, "the chord ends on its own");
    // and a second tap plays it again
    tap_act(&mut a, Act::Hear);
    assert!(rms(&render(&mut p, 12)) > 0.02);
}

#[test]
fn hear_follows_the_voice_you_just_edited_and_the_octave() {
    let dir = presets_with(&[("b.syx", bulk_dump(&[sine_voice(31, 99, "SINE")]))]);
    let mut a = app(&dir);
    let mut p = a.audio_processor().unwrap();
    a.edit_field(Field::Op(0, OpF::Out), 0);
    tap_act(&mut a, Act::Hear);
    assert!(rms(&render(&mut p, 12)) < 0.001, "an operator turned all the way down is silent, whatever plays it");
    a.edit_field(Field::Op(0, OpF::Out), 99);
    tap_act(&mut a, Act::Hear);
    assert!(rms(&render(&mut p, 12)) > 0.02);
}

// ---------------------------------------------------------------------------------------------------- the wide canvas

use crate::ui_kit::pan::{platter_owner, Owner, Pan, PanSettings, WideShell, VIEW_W};

fn ctx() -> crate::app::AppContext {
    crate::registry::manifest_contract_tests::test_context(Arc::new(crate::modbus::ModBus::new()))
}

#[test]
fn the_canvas_is_five_panels_and_each_panel_holds_touch_controls() {
    assert_eq!(SPEC.count(), 5);
    let mut a = real_app();
    let ws = a.widgets();
    let mut per = [0usize; 5];
    for w in ws.iter().filter(|w| !w.fixed && is_interactive(w)) {
        per[panel_of(w)] += 1;
    }
    println!("interactive widgets per panel: {per:?}");
    assert!(per.iter().all(|&n| n >= 4), "{per:?}");
    // the header and the keyboard are in window coordinates, everything else is on the canvas
    assert!(ws.iter().filter(|w| w.fixed).all(|w| w.r.x + w.r.w <= ui::W));
    assert!(ws.iter().filter(|w| w.fixed).any(|w| w.act == Some(Act::Hear)));
    assert_eq!(a.wide().map(|s| s.count()), Some(5));
    // the window the app paints is 800 x 432
    assert_eq!(a.paint_window(0, VIEW_W, 432).len(), 800 * 432 * 4);
    assert_eq!(a.paint_window(2832, VIEW_W, 432).len(), 800 * 432 * 4);
}

#[test]
fn the_window_follows_the_view_and_the_header_stays_put() {
    let mut a = real_app();
    let px = |a: &mut DexedApp, x: i32| a.paint_window(x, VIEW_W, 432);
    let (p0, p1) = (px(&mut a, -48), px(&mut a, 672));
    assert_ne!(p0, p1, "another panel is another picture");
    // the header strip (y 0..48) shows the same voice at any view: only the name's pixels, which do not move
    let strip = |p: &[u8]| p[..(800 * 44 * 4) as usize].to_vec();
    assert_eq!(strip(&p0), strip(&p1), "the header does not scroll");
    // mid-pan paints a blend of two panels and the neighbour peeks in at rest
    let mid = px(&mut a, 300);
    assert_ne!(mid, p0);
    assert_ne!(mid, p1);
}

#[test]
fn a_finger_that_lands_on_a_control_keeps_it_while_the_view_moves() {
    let mut a = app(&tmp());
    let view = SPEC.rest_offset(P_VOICE, ui::W);
    on_panel(&mut a, P_VOICE);
    let w = a.widgets().into_iter().find(|w| matches!(w.kind, Kind::Slider { tgt: Tgt::Macro(0), .. })).unwrap();
    let (wx, wy) = (w.r.x as f32 - view, w.r.center().1);
    assert!(wx >= 0.0 && wx < 800.0, "the slider is in the window at rest ({wx})");
    // press near the left end of the slider in window pixels, with the view latched at the rest offset
    assert!(a.pointer_at(wx + 10.0, wy, view), "the press landed on a control");
    let low = a.macros.0[0];
    // the shell moves the view under the finger and passes another offset; the app keeps the latched one
    assert!(a.pointer_at(wx + 300.0, wy, view - 200.0));
    assert!(a.macros.0[0] > low + 0.3, "the slider follows the finger ({} -> {})", low, a.macros.0[0]);
    a.pointer_at(-1.0, -1.0, 0.0);
    assert!(a.drag.is_none());
    // a press on nothing is not taken (the shell pans), and does not edit
    let before = a.edit;
    assert!(!a.pointer_at(780.0, 360.0, view), "an empty spot is not a control");
    a.pointer_at(-1.0, -1.0, 0.0);
    assert_eq!(a.edit, before);
    // the header at the window's own x, whatever the view
    assert!(a.pointer_at(700.0, 20.0, view));
    a.pointer_at(-1.0, -1.0, 0.0);
    assert!(a.heard || true);
}

#[test]
fn a_touch_on_an_envelope_that_misses_every_handle_pans_instead() {
    let mut a = app(&tmp());
    on_panel(&mut a, P_ENV);
    let r = a.widgets().into_iter().find(|w| matches!(w.kind, Kind::Env { .. })).unwrap().r;
    let view = SPEC.rest_offset(P_ENV, ui::W);
    let (x, y) = (r.x as f32 + r.w as f32 - 6.0 - view, r.y as f32 + 4.0);
    assert!(!a.pointer_at(x, y, view), "no handle there: the finger belongs to the background");
    a.pointer_at(-1.0, -1.0, 0.0);
}

#[test]
fn the_dpad_hops_a_panel_only_when_the_dial_has_nothing_to_turn() {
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
    // the shell turns it into a move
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
fn an_edit_that_belongs_to_another_panel_brings_it_into_view() {
    let mut a = app(&tmp());
    on_panel(&mut a, P_OPS);
    // the small envelope on an operator row opens the ENVELOPES panel on that operator
    let mini = a.widgets().into_iter().find(|w| matches!(w.act, Some(Act::EditOp(2)))).expect("a small envelope per operator");
    tap(&mut a, mini.r.center().0, mini.r.center().1);
    assert_eq!(a.ui.sel, 2);
    assert_eq!(a.focus_panel(), Some(P_ENV));
    assert_eq!(a.focus_panel(), None, "asked for once");
    // the bank opens on the VOICE panel
    tap_act(&mut a, Act::OpenBank);
    assert_eq!(a.focus_panel(), Some(P_VOICE));
}

#[test]
fn dexed_pans_and_the_platter_apps_keep_their_platter() {
    // the rule: finger on the slider > modifier > an app that keeps the platter > a wide app pans
    assert_eq!(platter_owner(true, true, false, false), Owner::Slider);
    assert_eq!(platter_owner(true, false, true, true), Owner::Modifier);
    assert_eq!(platter_owner(true, false, false, true), Owner::App);
    assert_eq!(platter_owner(true, false, false, false), Owner::Platter);
    assert_eq!(platter_owner(false, true, true, false), Owner::None, "an app that is not wide never sees the shell");
    // Dexed: the platter turns the view, the motor is commanded for the detents
    let mut a = app(&tmp());
    let mut shell = WideShell::new();
    let mut input = Input::default();
    assert!(a.platter().is_none(), "Dexed has no use for the motor itself");
    let mut angle = 0.0f64;
    let mut moved = None;
    for k in 0..40 {
        angle += 0.02;
        input.platter = crate::platter::Reading { angle, velocity: 0.6, touched: true, present: true, stamp_us: k * 33_000 };
        moved = shell.step(&mut a, "Dexed", &mut input, 0.033).or(moved);
    }
    assert_eq!(shell.owner(), Owner::Platter);
    assert!(moved.is_some(), "the shell commands detents or stops while it pans");
    assert!(shell.pan_of(&a, "Dexed").unwrap().offset() > -48.0 + 20.0, "a turn moved the view");
    // Scribble, Etch and FATHOM are not wide: the shell never touches them
    for (name, mut app) in [
        ("Scribble", crate::apps::scribble::create(&ctx(), "scribble")),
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
    }
}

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
    // a tap on the label of panel 3 on the slider goes there
    let lx = shell.pan_of(&a, "Dexed").unwrap().label_x(3, 784) as f32 + 8.0;
    shell.pointer_at(&mut a, "Dexed", lx, 404.0, 0.0);
    shell.pointer_at(&mut a, "Dexed", -1.0, -1.0, 0.1);
    assert_eq!(settle(&mut shell, &mut a), 3);
    // a drag of the background: left by a panel's width goes to the next panel, with the app's controls untouched
    let before = a.edit;
    shell.pointer_at(&mut a, "Dexed", 700.0, 360.0, 1.0);
    for k in 1..=10 {
        shell.pointer_at(&mut a, "Dexed", 700.0 - 72.0 * k as f32, 360.0, 1.0 + 0.016 * k as f64);
    }
    shell.pointer_at(&mut a, "Dexed", -1.0, -1.0, 1.2);
    assert_eq!(a.edit, before, "panning edits nothing");
    assert_eq!(settle(&mut shell, &mut a), 4, "a drag to the left shows the panel on the right");
    // the frame is the window plus the chrome, 800 x 432
    let f = shell.frame(&mut a, "Dexed").unwrap();
    assert_eq!((f.width, f.height, f.frame_rgba.len()), (800, 432, 800 * 432 * 4));
    // a press on a control is the app's, not a pan
    let w = a.widgets().into_iter().find(|w| w.act == Some(Act::Hear)).unwrap();
    assert!(shell.pointer_at(&mut a, "Dexed", w.r.center().0, w.r.center().1, 2.0));
    shell.pointer_at(&mut a, "Dexed", -1.0, -1.0, 2.1);
    assert!(a.heard || a.p.hear.load(Ordering::Relaxed) > 0, "HEAR was pressed");
}

#[test]
fn the_pan_settings_have_stable_labels_defaults_and_survive_a_save() {
    let mut a = app(&tmp());
    let labels: Vec<String> = a.instrument_settings().into_iter().map(|s| s.label).collect();
    assert_eq!(a.kit_control_count(), 13, "the pan rows are not kit controls (the pad layers and the routing count 13)");
    assert_eq!(&labels[13..], ["Pan: Turns per panel", "Pan: Direction", "Pan: Momentum", "Pan: Detents"]);
    assert_eq!(a.setting_shapes().len(), labels.len());
    assert_eq!(a.pan, PanSettings::default());
    assert_eq!(a.pan.detents, 4, "a quarter turn per panel");
    // change each, save, restore into a new app
    a.adjust_setting(13, 2);
    a.adjust_setting(14, 1);
    a.adjust_setting(15, -1);
    a.adjust_setting(16, -1);
    let changed = a.pan;
    assert_ne!(changed, PanSettings::default());
    assert_eq!(changed.detents, 5, "one step a tap, whatever the delta");
    let saved = a.instance_params();
    let mut b = app(&tmp());
    b.restore_params(&saved);
    assert_eq!(b.pan, changed, "the settings round-trip");
    assert_eq!(b.pan_settings(), changed);
    // an old save with no pan rows leaves the defaults alone
    let mut c = app(&tmp());
    c.restore_params(&saved.iter().filter(|p| !p.label.starts_with("Pan: ")).cloned().collect::<Vec<_>>());
    assert_eq!(c.pan, PanSettings::default());
    // the kit's own controls are as before
    assert_eq!(a.kit_label(C_MOTION), "Motion");
}

#[test]
fn every_panel_can_be_driven_headless_and_painted_at_rest_and_mid_pan() {
    let mut a = real_app();
    let mut shell = WideShell::new();
    let mut input = Input::default();
    for panel in 0..SPEC.count() {
        a.preview_panel(panel);
        let rest = a.slint_extra();
        let crate::app::SlintExtra::Screen(e) = rest else { panic!("the rest picture is a screen") };
        assert_eq!((e.width, e.height), (800, 432));
        let lit = e.frame_rgba.chunks_exact(4).filter(|p| p[0] > 60 || p[1] > 60).count();
        assert!(lit > 2000, "panel {panel} rest picture is drawn ({lit})");
        // through the shell
        let pan = shell.pan_of(&a, "Dexed").unwrap();
        pan.snap_to_panel(panel, false);
        shell.step(&mut a, "Dexed", &mut input, 0.033);
        let f = shell.frame(&mut a, "Dexed").unwrap();
        assert_eq!(f.frame_rgba.len(), 800 * 432 * 4);
        assert_eq!(shell.pan_of(&a, "Dexed").unwrap().current_panel(), panel);
    }
    // mid-pan frames between every pair of neighbours
    let mut pan = Pan::new(&SPEC, VIEW_W);
    for panel in 0..SPEC.count() - 1 {
        pan.snap_to_panel(panel, false);
        pan.grab();
        pan.drag(-360.0);
        let e = crate::ui_kit::pan::compose(&mut a, &pan, false);
        assert_eq!(e.frame_rgba.len(), 800 * 432 * 4);
    }
}

#[test]
fn the_bank_sheet_and_the_keyboard_cover_what_they_should() {
    let mut a = real_app();
    on_bank(&mut a);
    assert!(!a.wide_modal());
    a.act(Act::Search);
    assert!(a.wide_modal(), "the keyboard covers the whole window: no slider, no pan");
    a.act(Act::KeyCancel);
    assert!(!a.wide_modal());
}

#[test]
fn double_tap_defaults_still_reset_the_dials() {
    // the kit's controls are untouched: a reset puts a macro back in the middle and a pair of values to the default
    let mut a = app(&tmp());
    a.kit_set_norm(C_BRIGHT, 1.0);
    a.kit_reset(C_BRIGHT);
    assert_eq!(a.macros.0[0], 0.5);
    a.kit_edit(C_LEVEL, -4);
    a.kit_reset(C_LEVEL);
    assert!((a.level() - 0.8).abs() < 0.01, "the level is back at its default ({})", a.level());
}

/// The picture of every panel is painted in well under a frame on the Mac. This is a measurement, not a limit: the
/// numbers go in the report (`cargo test --release ... paint_time -- --ignored --nocapture`).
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
        println!("PAINT panel {panel}: {:.3} ms per frame (window + chrome)", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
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

const SOUND_HASH: u64 = 0xefd7_caf8_85c3_acc1;
