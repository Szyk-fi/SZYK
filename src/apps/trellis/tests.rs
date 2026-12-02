use super::*;

fn app() -> Trellis {
    let mut t = Trellis::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None, Clock::shared());
    t.slide = None;
    t
}

fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..blocks {
        let mut buf = vec![0.0f32; 512 * 2];
        p.process(&mut buf, 2, 48_000.0);
        assert!(buf.iter().all(|v| v.is_finite() && v.abs() <= 1.0), "output stays finite and inside full scale");
        out.extend(buf.iter().step_by(2));
    }
    out
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn keys(a: &mut Trellis, notes: &[u8], vel: u8) {
    let mut input = Input::default();
    for &n in notes {
        input.midi_keys.0[n as usize] = vel;
    }
    a.tick(&input);
}

#[test]
fn one_key_sounds_a_chord_and_dies_away() {
    let mut a = app();
    let mut p = a.audio_processor().unwrap();
    assert!(rms(&render(&mut p, 4)) < 1e-6, "silent before a key");
    keys(&mut a, &[60], 100);
    render(&mut p, 6);
    assert!(rms(&render(&mut p, 30)) > 0.01, "a held key sounds");
    assert!(a.shown.as_ref().unwrap().notes.len() >= 3, "a chord, not a note");
    keys(&mut a, &[60], 0);
    render(&mut p, 400);
    assert!(rms(&render(&mut p, 10)) < 0.003, "the release dies away");
}

#[test]
fn the_triad_hold_picks_the_family_and_extensions_add_notes() {
    let mut a = app();
    a.set_step(C_KEYLOCK, 0);
    a.set_step(C_TYPE_LATCH, 1);
    keys(&mut a, &[60], 100);
    let major = a.shown.clone().unwrap().notes;
    assert!(major.contains(&64) && major.contains(&67), "{major:?}");
    keys(&mut a, &[60], 0);
    a.set_step(C_TYPE_LATCH, 2);
    keys(&mut a, &[60], 100);
    let minor = a.shown.clone().unwrap().notes;
    assert!(minor.contains(&63) && !minor.contains(&64), "{minor:?}");
    // An extension held down while the key is down re-voices the chord with more notes.
    a.set_step(C_EXT_LATCH, 2);
    keys(&mut a, &[60], 100);
    assert!(a.shown.clone().unwrap().notes.len() > minor.len());
}

#[test]
fn every_factory_sound_plays_and_stays_finite() {
    let mut a = app();
    let mut p = a.audio_processor().unwrap();
    for s in 0..NUM_SOUNDS {
        a.load_sound(s);
        keys(&mut a, &[60], 100);
        render(&mut p, 4);
        let e = rms(&render(&mut p, 12));
        assert!(e > 0.003, "sound {s} ({}) is audible ({e})", SOUNDS[s].0);
        keys(&mut a, &[60], 0);
        render(&mut p, 40);
    }
}

#[test]
fn the_keep_switches_hold_the_play_mode_and_effects_across_sounds() {
    let mut a = app();
    a.set_step(C_PERF_MODE, 4);
    a.set_step(C_LOCK_PERF, 1);
    a.set_step(C_LOCK_FX, 1);
    a.p.vals[C_FX0 + 3].set(0.9);
    a.step_sound(1);
    assert_eq!(a.step_of(C_PERF_MODE), 4);
    assert!((a.val(C_FX0 + 3) - 0.9).abs() < 1e-6);
    a.set_step(C_LOCK_PERF, 0);
    a.set_step(C_LOCK_FX, 0);
    a.step_sound(1);
    assert!(a.val(C_FX0 + 3) < 0.9, "without Keep Effects the new sound brings its own");
}

#[test]
fn moments_snapshot_round_trips() {
    let mut a = app();
    a.p.vals[C_CUTOFF].set(0.33);
    let snap = a.kit_snapshot();
    a.p.vals[C_CUTOFF].set(0.9);
    a.kit_recall(&snap);
    assert!((a.val(C_CUTOFF) - 0.33).abs() < 1e-6);
}

#[test]
fn every_control_has_a_label_and_a_value() {
    let a = app();
    for i in 0..N {
        let (n, v) = a.text(i);
        assert!(!n.is_empty() && !v.is_empty(), "control {i}");
    }
}

fn wav(path: &std::path::Path, l: &[f32]) {
    let mut b = Vec::new();
    let n = (l.len() * 2) as u32;
    b.extend(b"RIFF");
    b.extend((36 + n * 2).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(48_000u32.to_le_bytes());
    b.extend((48_000u32 * 4).to_le_bytes());
    b.extend(4u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((n * 2).to_le_bytes());
    for s in l {
        let v = (s.clamp(-1.0, 1.0) * 32000.0) as i16;
        b.extend(v.to_le_bytes());
        b.extend(v.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// Renders the demo recordings: `TRELLIS_DEMO_DIR=/some/dir cargo test --release trellis::tests::render_demos -- --ignored`.
#[test]
#[ignore]
fn render_demos() {
    let Some(dir) = std::env::var_os("TRELLIS_DEMO_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let progression = |a: &mut Trellis, p: &mut Box<dyn AudioProcessor>, mode: usize, sound: usize| {
        a.load_sound(sound);
        a.set_step(C_KEYLOCK, 0);
        a.set_step(C_PERF_MODE, mode);
        a.p.vals[C_PERF_AMT].set(0.35);
        a.p.vals[C_FX0].set(0.3);
        let mut out = Vec::new();
        // C, Am, F, G7 as played on one key each: the Triad Hold picks the family, the Extension Hold the seventh.
        for (note, fam, ext) in [(60u8, 1usize, 0usize), (57, 2, 0), (65, 1, 0), (67, 1, 2)] {
            a.set_step(C_TYPE_LATCH, fam);
            a.set_step(C_EXT_LATCH, ext);
            keys(a, &[note], 100);
            out.extend(render(p, 150));
            keys(a, &[note], 0);
            out.extend(render(p, 30));
        }
        out
    };
    for (name, mode, sound) in [("chords-pad", 0usize, 0usize), ("strum", 1, 3), ("arp", 4, 9)] {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        let out = progression(&mut a, &mut p, mode, sound);
        assert!(rms(&out) > 0.01);
        wav(&dir.join(format!("trellis-{name}.wav")), &out);
    }
}

#[test]
fn the_trig_input_plays_the_chord_of_the_key_and_v_oct_transposes_it() {
    let mut a = app();
    a.set_step(C_KEYLOCK, 0);
    a.set_step(C_TYPE_LATCH, 1);
    a.trig.set(1.0);
    a.tick(&Input::default());
    let c = a.shown.clone().unwrap().notes;
    assert!(c.contains(&60) && c.contains(&64) && c.contains(&67), "{c:?}");
    a.trig.set(0.0);
    a.tick(&Input::default());
    assert!(a.down.is_empty(), "the gate going low lets the chord go");
    a.v_oct.set(2.0 / 60.0);
    a.trig.set(1.0);
    a.tick(&Input::default());
    let d = a.shown.clone().unwrap().notes;
    assert!(d.contains(&62) && d.contains(&66), "two semitones up: {d:?}");
}

/// The routes come first in the menu, then STOP, and no control id moved: the display order is its own layer.
#[test]
fn the_menu_lists_the_routes_first_and_no_control_id_moves() {
    let a = app();
    let rows = a.rows();
    assert_eq!(rows.len(), MENU_LEN);
    let names: Vec<&str> = rows.iter().take(5).map(|r| r.0.as_str()).collect();
    assert_eq!(names, ["Chords To", "Play To", "Bass To", "Stop Sound", "Sound"]);
    let mut seen = [false; MENU_LEN];
    for &i in MENU_ORDER.iter() {
        assert!(!seen[i], "{i} listed twice");
        seen[i] = true;
    }
    assert!(seen.iter().all(|s| *s), "every control and the STOP row appear once");
    // The ids the saved patches and the stick / hand routes are keyed by.
    assert_eq!((C_ROUTE_CHORD, C_ROUTE_PERF, C_ROUTE_BASS, C_CUTOFF, C_FX_AMT, C_PERF_AMT, C_RES), (60, 61, 62, 1, 7, 6, 2));
    let settings = a.instrument_settings();
    assert_eq!(settings.len(), N, "the settings list is still one row per control id");
    assert_eq!(settings[C_ROUTE_CHORD].label, "Chords To");
    assert_eq!(settings[C_CUTOFF].label, "Cutoff");
    // The rest keep their id order.
    let rest: Vec<usize> = MENU_ORDER.iter().copied().skip(4).collect();
    assert!(rest.windows(2).all(|w| w[0] < w[1]));
}

/// The row under the cursor is edited by its control id, and the STOP row asks the runtime to stop the sound.
#[test]
fn the_menu_edits_by_id_and_the_stop_row_requests_a_stop() {
    let mut a = app();
    a.kit.menu = true;
    crate::app::take_stop_request();
    // Row 1 (display) is Play To: turning it must not touch control 1 (Cutoff), which is row 5.
    let cutoff = a.val(C_CUTOFF);
    let mut input = Input::default();
    input.knob2 = 1;
    a.list.selected = 1;
    a.tick(&input);
    assert_eq!(a.val(C_CUTOFF), cutoff, "Cutoff untouched by the route row");
    a.list.selected = 5;
    a.tick(&input);
    assert!(a.val(C_CUTOFF) > cutoff, "display row 5 edits control id 1");
    assert!(!crate::app::take_stop_request());
    // Turning the STOP row, or pressing it, stops; the other rows never do.
    a.list.selected = 3;
    let mut press = Input::default();
    press.knob2_press = true;
    a.tick(&press);
    assert!(crate::app::take_stop_request(), "pressing the STOP row asks for a stop");
    a.list.selected = 5;
    a.tick(&press);
    assert!(!crate::app::take_stop_request());
}

/// The play screen shows four dials on the chord pages: style, key, scale and sound.
#[test]
fn the_play_screen_shows_four_dials() {
    let mut a = app();
    a.tick(&Input::default());
    let crate::app::SlintExtra::Rove(r) = a.slint_extra() else { panic!("a Rove extra") };
    let labels: Vec<&str> = r.dials.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(labels, ["Chord Style", "Key", "Scale", "Sound"]);
    assert!(r.tag_left.contains("VOICE") && r.tag_right.contains("LOOP"), "{} / {}", r.tag_left, r.tag_right);
}
