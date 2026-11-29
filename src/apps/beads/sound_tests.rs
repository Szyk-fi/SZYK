//! The UI rebuild must not change one sample of the sound. The engine keeps global state (the firmware's random
//! generators), so two renders in one process differ and parallel tests disturb each other: every hash here is taken
//! by a fresh child process that runs exactly one render. The same patch must come out bit for bit the same with no UI
//! at all, with the classic screens ticking, and with the slide painted, touched and ticked without changing a control.

use super::*;

fn fnv(h: &mut u64, buf: &[f32]) {
    for s in buf {
        for b in s.to_bits().to_le_bytes() {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x100000001b3);
        }
    }
}

/// Renders 3 s of the fixed patch and hashes every output sample. `ui` runs once per block (a frame of the UI).
fn render(mut ui: impl FnMut(&mut BeadsApp, usize)) -> u64 {
    let audio_bus = Arc::new(AudioBus::new());
    let mut app = BeadsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::clone(&audio_bus), Arc::new(MixerBus::new()));
    let source = audio_bus.register("Source");
    app.params.source_l.store(1, Ordering::Relaxed);
    app.params.pots[POT_DRY_WET].set(0.9);
    app.params.pots[POT_TIME].set(0.1);
    app.params.pots[POT_TIME_AMT].set(0.8);
    app.params.pots[POT_PITCH_AMT].set(0.7);
    app.params.pots[POT_DENSITY].set(0.9);
    app.params.pots[POT_REVERB].set(0.4);
    app.params.pots[POT_FEEDBACK].set(0.3);
    let mut p = app.audio_processor().unwrap();
    let mut buffer = vec![0.0f32; 960];
    let mut h = 0xcbf29ce484222325u64;
    let mut phase = 0.0f32;
    for block in 0..300 {
        *source.lock().unwrap() = (0..480)
            .map(|_| {
                phase += 220.0 / 48000.0;
                0.5 * (phase * std::f32::consts::TAU).sin()
            })
            .collect();
        ui(&mut app, block);
        p.process(&mut buffer, 2, 48000.0);
        fnv(&mut h, &buffer);
    }
    h
}

/// What each child renders: the patch with nothing, the classic ticks, or the slide painted, touched and ticked.
fn render_mode(mode: &str) -> u64 {
    match mode {
        "classic" => render(|app, _| app.tick(&Input::default())),
        "wide" => {
            let dir = std::env::temp_dir().join(format!("beads-sound-{}", std::process::id()));
            render(|app, block| {
                if block == 0 {
                    app.set_wide(true);
                    app.set_dir(dir.clone());
                }
                app.tick(&Input::default());
                if block % 3 == 0 {
                    let _ = app.paint_wide();
                }
                // travel the slide with a finger on the bar and the names, and tap the theme moon: none of it is a control
                match block % 50 {
                    5 => {
                        app.pointer_wide(100.0 + (block % 7) as f32 * 90.0, 420.0);
                    }
                    7 | 22 => {
                        app.pointer_wide(-1.0, -1.0);
                    }
                    20 => {
                        app.pointer_wide(ui::MOON_X, ui::MOON_Y);
                    }
                    _ => {}
                }
            })
        }
        _ => render(|_, _| {}),
    }
}

/// The child: renders once for the mode in `BEADS_SOUND_MODE` and prints the hash.
#[test]
#[ignore = "run by the tests below, one fresh process each"]
fn sound_child() {
    let Ok(mode) = std::env::var("BEADS_SOUND_MODE") else { return };
    println!("BEADS HASH {mode} {:#018x}", render_mode(&mode));
}

fn hash_in_fresh_process(mode: &str) -> u64 {
    let exe = std::env::current_exe().unwrap();
    let out = std::process::Command::new(exe)
        .args(["--exact", "apps::beads::sound_tests::sound_child", "--ignored", "--nocapture", "--test-threads=1"])
        .env("BEADS_SOUND_MODE", mode)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let line = text.lines().find(|l| l.contains(&format!("BEADS HASH {mode} "))).unwrap_or_else(|| panic!("no hash from the child for {mode}:\n{text}\n{}", String::from_utf8_lossy(&out.stderr)));
    u64::from_str_radix(line.rsplit("0x").next().unwrap().trim(), 16).unwrap()
}

#[test]
fn the_fixed_patch_renders_the_same_samples_in_every_process() {
    let a = hash_in_fresh_process("base");
    let b = hash_in_fresh_process("base");
    eprintln!("BEADS GOLDEN {a:#018x}");
    assert_eq!(a, b, "the patch is deterministic in a fresh process");
}

#[test]
fn painting_touching_and_ticking_the_slide_does_not_change_one_sample() {
    let base = hash_in_fresh_process("base");
    let classic = hash_in_fresh_process("classic");
    let wide = hash_in_fresh_process("wide");
    assert_eq!(base, classic, "ticking the classic screens leaves the sound alone");
    assert_eq!(base, wide, "the slide's UI changed the sound");
}
