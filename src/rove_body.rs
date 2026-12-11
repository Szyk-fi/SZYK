//! The ROVE's body as the simulator draws it (docs/ROVE_BODY.md): a 7" 1080p AMOLED (native 1080x1920 portrait, used
//! landscape as 1920x1080), a 4 x 4 pad grid, ONE right-hand depth sensor three cartridge slots and a MIDI in jack on the top wall. There
//! is no speaker, no left sensor and no function keys. The numbers are millimetres from the plate's top-left corner (x
//! right, y down) and are a simulator layout, not a checked mechanical drawing.
//!
//! `examples/slint_common/frame_body.slint` draws these numbers (it repeats them as literals; the tests below read the
//! file and fail if a number here is missing from it).

/// Body: width, height.
pub const BODY: (f32, f32) = (260.0, 100.0);
/// The panel's active area (x, y, width, height). The 7" 16:9 panel is 154.9056 x 87.1344 mm.
pub const PANEL: (f32, f32, f32, f32) = (8.5472, 6.4328, 154.9056, 87.1344);
/// The panel's logical screen in the shell: 960 x 540 px, drawn at 2x on the 1920 x 1080 panel.
pub const LOGICAL: (f32, f32) = (960.0, 540.0);
/// Pixels per millimetre in the enclosure view: the panel's width is the 960 px logical screen.
pub const PX_PER_MM: f32 = 960.0 / 154.9056;
/// Pads: 20 mm squares, 21 mm pitch, first pad's top-left corner.
pub const PAD_SIZE: f32 = 20.0;
pub const PAD_PITCH: f32 = 21.0;
pub const PAD_ORIGIN: (f32, f32) = (171.0, 12.0);
/// The one depth sensor's slot (x, y, width, height) and its 48 px touch box (x, width).
pub const SENSOR: (f32, f32, f32, f32) = (247.0, 3.6, 6.0, 2.8);
pub const SENSOR_TOUCH: (f32, f32) = (244.0, 12.0);
/// Cartridge slots on the top wall: centres and width.
pub const SLOTS: [f32; 3] = [28.0, 84.0, 140.0];
pub const SLOT_WIDTH: f32 = 40.0;
/// MIDI in: a 3.5 mm TRS-A jack on the top wall (centre x, centre y, drawn diameter), clear of the slots and the sensor.
pub const MIDI_JACK: (f32, f32, f32) = (205.0, 3.2, 4.6);
/// The battery is 2S (two cells in series).
pub const BATTERY_CELLS: u32 = 2;

/// Smallest touch box the simulator gives anything clickable, in pixels.
pub const MIN_TOUCH_PX: f32 = 48.0;

/// An axis-aligned box in millimetres (x0, y0, x1, y1).
pub type Rect = (f32, f32, f32, f32);

/// Millimetres to pixels in the enclosure view.
pub fn px(mm: f32) -> f32 {
    mm * PX_PER_MM
}

/// Pad `i` (row-major, 0 to 15) as a box.
pub fn pad(i: usize) -> Rect {
    let (r, c) = ((i / 4) as f32, (i % 4) as f32);
    let (x, y) = (PAD_ORIGIN.0 + c * PAD_PITCH, PAD_ORIGIN.1 + r * PAD_PITCH);
    (x, y, x + PAD_SIZE, y + PAD_SIZE)
}

/// Cartridge slot `i` (0 to 2) as a box along the top wall (the mark is 5 px tall).
pub fn slot(i: usize) -> Rect {
    let c = SLOTS[i];
    (c - SLOT_WIDTH / 2.0, 0.0, c + SLOT_WIDTH / 2.0, 5.0 / PX_PER_MM)
}

/// What one Vol+ / Vol- press is worth on the master volume: 5 %.
pub const VOLUME_STEP: f32 = 0.05;

/// What Vol+ / Vol- do to the master volume: 5 % a step, held keys repeat one step every 100 ms (see `HoldRepeat` in the
/// shell), clamped to 0 to 100 %, to whole percents. The Mixer's own Master Volume row goes up to 150 %: when it was set
/// above 100 % there, Vol+ leaves it where it is (never pulls it down to 100 %) and Vol- steps down from where it is.
pub fn volume_after(volume: f32, steps: i32) -> f32 {
    let ceiling = volume.max(1.0);
    let next = (volume + VOLUME_STEP * steps as f32).clamp(0.0, ceiling);
    (next * 100.0).round() / 100.0
}

/// Applies Vol+ / Vol- steps to the one master volume (the `Arc<AtomicF32>` the audio engine reads, the Mixer app's
/// Master Volume row shows and changes, and Push 2 moves) and returns the new level. A plain atomic store: the audio
/// thread never waits for it, and only the UI thread ever writes it from the shell.
pub fn apply_volume_steps(master: &crate::util::AtomicF32, steps: i32) -> f32 {
    let next = volume_after(master.get(), steps);
    master.set(next);
    next
}

/// The command that starts the simulator again from cold: this same executable with the same arguments. The Power key
/// runs it and then quits the running window. A new process is the one honest cold start: the app list, every app's
/// state, the audio engine and its threads, the MIDI and gamepad listeners, the platter bench and the settings all start
/// from their defaults exactly as at launch, and nothing leaks into the new run. Nothing on disk is touched: saved
/// patches, presets, settings and the SD folder stay as they are.
pub fn restart_command(exe: &std::path::Path, args: impl IntoIterator<Item = std::ffi::OsString>) -> std::process::Command {
    let mut command = std::process::Command::new(exe);
    command.args(args);
    command
}

#[cfg(test)]
fn overlap(a: Rect, b: Rect) -> bool {
    a.0 < b.2 - 1e-4 && b.0 < a.2 - 1e-4 && a.1 < b.3 - 1e-4 && b.1 < a.3 - 1e-4
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY_SRC: &str = include_str!("../examples/slint_common/frame_body.slint");
    const FRAME: &str = include_str!("../examples/slint_common/device_frame.slint");

    #[test]
    fn panel_is_the_960_by_540_logical_screen_at_16_to_9() {
        assert!((px(PANEL.2) - LOGICAL.0).abs() < 0.01);
        assert!((px(PANEL.3) - LOGICAL.1).abs() < 0.5, "{}", px(PANEL.3));
        assert!((LOGICAL.0 * 2.0, LOGICAL.1 * 2.0) == (1920.0, 1080.0));
    }

    #[test]
    fn everything_fits_in_the_body_and_nothing_overlaps_the_panel() {
        let panel = (PANEL.0, PANEL.1, PANEL.0 + PANEL.2, PANEL.1 + PANEL.3);
        assert!(panel.2 < BODY.0 && panel.3 < BODY.1);
        for i in 0..16 {
            let p = pad(i);
            assert!(p.2 <= BODY.0 && p.3 <= BODY.1 && p.0 >= 0.0, "pad {i} {p:?}");
            assert!(!overlap(p, panel), "pad {i} over the panel");
            for j in (i + 1)..16 {
                assert!(!overlap(p, pad(j)), "pads {i} and {j} overlap");
            }
        }
        let touch = (SENSOR_TOUCH.0, 0.0, SENSOR_TOUCH.0 + SENSOR_TOUCH.1, 48.0 / PX_PER_MM);
        assert!(touch.2 <= BODY.0, "the sensor box leaves the body");
        for i in 0..16 {
            assert!(!overlap(touch, pad(i)), "the sensor box covers pad {i}");
        }
    }

    #[test]
    fn three_cartridge_slots_are_larger_than_before_and_do_not_touch() {
        assert_eq!(SLOTS.len(), 3);
        assert!(SLOT_WIDTH > 28.6, "wider than the old 28.6 mm marks");
        let jack = (MIDI_JACK.0 - MIDI_JACK.2 / 2.0, 0.0, MIDI_JACK.0 + MIDI_JACK.2 / 2.0, MIDI_JACK.1 * 2.0);
        assert!(!overlap(jack, (SENSOR_TOUCH.0, 0.0, SENSOR_TOUCH.0 + SENSOR_TOUCH.1, 48.0 / PX_PER_MM)), "the jack sits under the sensor box");
        for i in 0..3 {
            assert!(slot(i).0 >= 0.0 && slot(i).2 <= BODY.0 && !overlap(slot(i), jack));
            for j in (i + 1)..3 {
                assert!(!overlap(slot(i), slot(j)), "slots {i} and {j} overlap");
            }
        }
    }

    #[test]
    fn the_device_is_a_2s_battery_unit() {
        assert_eq!(BATTERY_CELLS, 2);
    }

    #[test]
    fn volume_steps_are_5_percent_and_clamp() {
        assert!((volume_after(0.5, 1) - 0.55).abs() < 1e-6);
        assert!((volume_after(0.5, -3) - 0.35).abs() < 1e-6);
        assert_eq!(volume_after(0.99, 8), 1.0);
        assert_eq!(volume_after(0.01, -8), 0.0);
        assert_eq!(volume_after(1.0, 1), 1.0, "100 % is the top of the keys");
        assert_eq!(volume_after(0.0, -1), 0.0, "and 0 % the bottom");
        // twenty presses sweep the whole range with no float drift
        let mut v = 0.0;
        for _ in 0..20 { v = volume_after(v, 1); }
        assert_eq!(v, 1.0);
        for _ in 0..20 { v = volume_after(v, -1); }
        assert_eq!(v, 0.0);
        // the Mixer can set the master to 150 %: Vol+ keeps it, Vol- steps down from it
        assert_eq!(volume_after(1.3, 1), 1.3);
        assert!((volume_after(1.3, -1) - 1.25).abs() < 1e-6);
    }

    #[test]
    fn vol_keys_move_the_gain_the_audio_engine_and_the_mixer_app_share() {
        use crate::app::{App, Input};
        use crate::audio_bus::AudioBus;
        use crate::mixer_bus::MixerBus;
        use crate::util::AtomicF32;
        use std::sync::Arc;
        let master = Arc::new(AtomicF32::new(1.0));
        let engine = crate::audio::new_engine(Arc::clone(&master));
        let mut mixer = crate::apps::mixer::MixerApp::new(Arc::clone(&master), Arc::new(MixerBus::new()), Arc::new(AtomicF32::new(3.0)), Arc::new(AudioBus::new()));
        mixer.on_enter();
        let shown = |m: &crate::apps::mixer::MixerApp| m.display_rows().into_iter().find(|r| r.0 == "Master Volume").map(|r| r.1).expect("the mixer has a Master Volume row");
        mixer.tick(&Input::default());
        assert_eq!(shown(&mixer), "100%");
        assert!((apply_volume_steps(&master, -1) - 0.95).abs() < 1e-6);
        mixer.tick(&Input::default());
        assert_eq!(shown(&mixer), "95%", "the Mixer shows what Vol- did");
        for _ in 0..30 { apply_volume_steps(&master, -1); }
        mixer.tick(&Input::default());
        assert_eq!(shown(&mixer), "0%", "clamped at the bottom");
        assert_eq!(master.get(), 0.0);
        for _ in 0..3 { apply_volume_steps(&master, 1); }
        mixer.tick(&Input::default());
        assert_eq!(shown(&mixer), "15%");
        for _ in 0..40 { apply_volume_steps(&master, 1); }
        mixer.tick(&Input::default());
        assert_eq!(shown(&mixer), "100%", "clamped at the top");
        // the other way round: the Mixer moves it, the keys carry on from there
        master.set(0.5);
        assert!((apply_volume_steps(&master, 1) - 0.55).abs() < 1e-6);
        // the engine reads the very same atomic (it is the `Arc` it was built with): test, mixer and engine hold one each
        assert_eq!(Arc::strong_count(&master), 3);
        drop(engine);
    }

    #[test]
    fn the_power_key_restarts_this_executable_with_its_arguments_and_leaves_the_disk_alone() {
        use std::ffi::OsString;
        let exe = std::env::current_exe().unwrap();
        let args: Vec<OsString> = vec!["--exact".into(), "no_such_test_name_for_the_restart_check".into(), "--quiet".into()];
        let command = restart_command(&exe, args.clone());
        assert_eq!(command.get_program(), exe.as_os_str());
        assert_eq!(command.get_args().map(|a| a.to_os_string()).collect::<Vec<_>>(), args);
        // really start it: the test harness binary runs, finds no such test and exits 0, which is a new process coming up
        let mut command = restart_command(&exe, args);
        let status = command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().expect("the restarted process starts");
        assert!(status.success(), "{status:?}");
        // a missing executable is an error the shell can report, not a panic
        assert!(restart_command(std::path::Path::new("/no/such/portamax"), Vec::new()).spawn().is_err());
    }

    #[test]
    fn the_shell_draws_these_numbers() {
        for needle in ["171.0 + self.c * 21.0", "12.0 + self.r * 21.0", "20.0 * root.mm", "247.0 * root.mm", "3.6 * root.mm", "6.0 * root.mm", "2.8 * root.mm", "244.0 * root.mm", "[28.0, 84.0, 140.0]", "40.0 * root.mm", "205.0 * root.mm", "4.6 * root.mm", "8.5472", "6.4328", "154.9056", "87.1344"] {
            assert!(BODY_SRC.contains(needle), "frame_body.slint lacks {needle}");
        }
        for needle in ["154.9056", "8.5472 * root.mm", "6.4328 * root.mm", "260 * root.mm", "100 * root.mm"] {
            assert!(FRAME.contains(needle), "device_frame.slint lacks {needle}");
        }
    }

    #[test]
    fn the_old_hardware_is_gone_from_the_shell() {
        let all = [BODY_SRC, FRAME, include_str!("../examples/slint_common/frame_chrome.slint")].join("\n");
        for old in ["Speaker", "speaker grille", "F1  SETTINGS", "F2  HOME", "F3  STOP", "F4  MIXER", "HAND L", "7.4px", "199.7"] {
            assert!(!all.contains(old), "stale from the old device: {old}");
        }
    }

    #[test]
    fn no_text_on_the_body_is_under_14_px() {
        for line in BODY_SRC.lines().filter(|l| l.contains("font-size")) {
            for part in line.split("font-size:").skip(1) {
                let n: String = part.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                if let Ok(v) = n.parse::<f32>() {
                    assert!(v >= 14.0, "body text {v}px: {line}");
                }
            }
        }
    }
}
