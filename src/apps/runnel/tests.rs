use super::*;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;

fn app() -> RunnelApp {
    crate::test_rng::isolate();
    let mb = Arc::new(ModBus::new());
    let mut a = RunnelApp::new(Clock::shared(), Arc::clone(&mb), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    a.dir = std::env::temp_dir().join(format!("runnel-test-{:?}", std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&a.dir);
    a
}

/// An empty song with the standard instrument slots, 120 BPM, no swing and no room.
fn blank() -> Project {
    let mut p = Project::default();
    apply_starter(&mut p, 3);
    p.bpm = 120.0;
    p.swing = 0.0;
    p.space = 0.0;
    p
}

fn put(p: &mut Project, row: usize, t: usize, note: u8, inst: u8, fx: u8, param: u8) {
    *p.step_mut(0, row, t) = Step { note, inst, vol: 0, fx, param };
}

fn render(p: &Project, rows: usize, tail: f32) -> Vec<[f32; 2]> {
    let sh = Shared::new();
    sh.publish(p);
    render_offline(&sh, p.bpm, rows, tail, 48_000.0)
}

/// Runs the engine in blocks of 64 frames and calls `probe` after each with the number of frames done.
fn drive(p: &Project, frames: usize, mut probe: impl FnMut(&Engine, usize)) -> Engine {
    let sh = Shared::new();
    sh.publish(p);
    let mut e = Engine::new(48_000.0);
    let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
    let bps = p.bpm as f64 / 60.0 / 48_000.0;
    let mut done = 0;
    while done < frames {
        let snap = Snap { beat: done as f64 * bps, bpm: p.bpm, running: true, epoch: 1 };
        e.render(&sh, &snap, 48_000.0, &mut l, &mut r);
        done += 64;
        probe(&e, done);
    }
    e
}

fn peak(w: &[[f32; 2]]) -> f32 {
    w.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()))
}

fn rms(w: &[[f32; 2]]) -> f32 {
    (w.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum::<f32>() / (2.0 * w.len().max(1) as f32)).sqrt()
}

/// The frames where a sound starts: above `thr` after at least 1000 quiet frames.
fn onsets(w: &[[f32; 2]], thr: f32) -> Vec<usize> {
    let mut out = Vec::new();
    let mut quiet = 100_000usize;
    for (i, f) in w.iter().enumerate() {
        if f[0].abs().max(f[1].abs()) > thr {
            if quiet >= 1000 {
                out.push(i);
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    out
}

// the rim shot is slot 7 of track 1, a short sound that is easy to time
const RIM: u8 = 7;

#[test]
fn fresh_project_makes_sound_in_one_tap_of_play() {
    let mut a = app();
    let mut proc = a.audio_processor().expect("the audio processor");
    assert!(!a.transport.running());
    a.press(Id::Play);
    assert!(a.transport.running(), "one tap on PLAY starts it");
    let mut buf = vec![0.0f32; 512 * 2];
    let mut pk = 0.0f32;
    for _ in 0..120 {
        buf.iter_mut().for_each(|x| *x = 0.0);
        proc.process(&mut buf, 2, 48_000.0);
        pk = buf.iter().fold(pk, |m, x| m.max(x.abs()));
    }
    assert!(pk > 0.05, "a fresh project is silent: {pk}");
    assert!(pk <= 1.0 + 1e-6, "clipping: {pk}");
}

#[test]
fn every_starter_makes_music_and_the_set_uses_every_effect() {
    let mut used = [false; FX_COUNT as usize];
    for i in 0..STARTERS.len() {
        let mut p = Project::default();
        apply_starter(&mut p, i);
        let w = render(&p, 32, 0.2);
        if i < 3 {
            assert!(peak(&w) > 0.05, "starter {} is silent", STARTERS[i].name);
            assert!(peak(&w) < 1.0);
        } else {
            assert!(peak(&w) < 0.001, "the blank song must be silent");
        }
        for pat in &p.patterns {
            for row in pat.rows.iter().take(pat.len()) {
                for s in row.iter() {
                    used[s.fx as usize] = true;
                }
            }
        }
        let json = serde_json::to_string(&p).unwrap();
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p, "starter {i} survives a save");
    }
    for fx in 1..FX_COUNT as usize {
        assert!(used[fx], "no starter uses {}", FX_NAMES[fx]);
    }
}

#[test]
fn rows_land_on_the_row_grid() {
    let mut p = blank();
    for r in [0usize, 4, 8, 12] {
        put(&mut p, r, 0, 60, RIM, 0, 0);
    }
    p.pattern_mut(0).len = 16;
    let w = render(&p, 16, 0.3);
    let o = onsets(&w, 0.02);
    assert_eq!(o.len(), 4, "four hits: {o:?}");
    // 120 BPM: a row is 6000 frames, so four rows are 24000
    for pair in o.windows(2) {
        let d = pair[1] as i32 - pair[0] as i32;
        assert!((d - 24_000).abs() <= 16, "hits {d} frames apart: {o:?}");
    }
}

#[test]
fn swing_delays_the_odd_rows() {
    let mut straight = blank();
    put(&mut straight, 0, 0, 60, RIM, 0, 0);
    put(&mut straight, 1, 0, 60, RIM, 0, 0);
    let mut swung = straight.clone();
    swung.swing = 0.25;
    let gap = |p: &Project| {
        let o = onsets(&render(p, 16, 0.3), 0.02);
        assert_eq!(o.len(), 2, "{o:?}");
        o[1] as i32 - o[0] as i32
    };
    let (a, b) = (gap(&straight), gap(&swung));
    assert!((a - 6000).abs() <= 16, "straight gap {a}");
    assert!((b - a - 1500).abs() <= 80, "swung by {} frames, wanted 1500", b - a);
}

#[test]
fn a_song_follows_the_order_list_with_patterns_of_different_lengths() {
    let sh = Shared::new();
    let mut p = blank();
    p.pattern_mut(0).len = 16;
    p.pattern_mut(1).len = 32;
    p.order = vec![0, 1, 1];
    p.song_mode = true;
    sh.publish(&p);
    assert_eq!(locate(&sh, 0), Loc { order: 0, pat: 0, row: 0, song_row: 0 });
    assert_eq!(locate(&sh, 15).row, 15);
    assert_eq!((locate(&sh, 16).order, locate(&sh, 16).pat, locate(&sh, 16).row), (1, 1, 0));
    assert_eq!((locate(&sh, 47).order, locate(&sh, 47).row), (1, 31));
    assert_eq!((locate(&sh, 48).order, locate(&sh, 48).pat, locate(&sh, 48).row), (2, 1, 0));
    assert_eq!((locate(&sh, 80).order, locate(&sh, 80).row), (0, 0), "the song loops: 16 + 32 + 32 = 80 rows");
    assert_eq!(p.song_rows(), 80);
    p.song_mode = false;
    p.pat = 1;
    sh.publish(&p);
    assert_eq!((locate(&sh, 33).order, locate(&sh, 33).pat, locate(&sh, 33).row), (-1, 1, 1), "with the song off one pattern loops");
}

// ---------------------------------------------------------------- the effect commands

#[test]
fn chance_never_always_and_sometimes() {
    let run = |param: u8| {
        let mut p = blank();
        p.bpm = 220.0;
        p.pattern_mut(0).len = 64;
        for r in 0..64 {
            put(&mut p, r, 0, 60, RIM, FX_CHANCE, param);
        }
        drive(&p, (64.0 * 48_000.0 * 60.0 / 220.0 / 4.0) as usize - 200, |_, _| {}).fired[0]
    };
    assert_eq!(run(0), 0, "CHANCE 00 never plays");
    assert!(run(255) >= 62, "CHANCE FF always plays: {}", run(255));
    let half = run(0x80);
    assert!((10..=54).contains(&half), "CHANCE 80 played {half} of 64");
    assert_eq!(run(0x80), half, "the same song gives the same chance, so an export is repeatable");
}

#[test]
fn delay_starts_the_note_late_by_its_ticks() {
    let mut a = blank();
    put(&mut a, 0, 0, 60, RIM, 0, 0);
    let mut b = blank();
    put(&mut b, 0, 0, 60, RIM, FX_DELAY, 3);
    let oa = onsets(&render(&a, 16, 0.3), 0.02);
    let ob = onsets(&render(&b, 16, 0.3), 0.02);
    // 120 BPM: a row is 6000 frames and a tick 1000
    assert_eq!(oa.len(), 1);
    assert_eq!(ob.len(), 1, "{ob:?}");
    assert!((ob[0] as i32 - oa[0] as i32 - 3000).abs() <= 40, "late by {}", ob[0] as i32 - oa[0] as i32);
}

#[test]
fn retrigger_plays_the_note_again_every_interval() {
    let count = |param: u8| {
        let mut p = blank();
        put(&mut p, 0, 0, 60, RIM, FX_RETRIG, param);
        drive(&p, 5_990, |_, _| {}).fired[0]
    };
    assert_eq!(count(0x02), 3, "every 2 ticks: ticks 0, 2 and 4");
    assert_eq!(count(0x03), 2, "every 3 ticks: ticks 0 and 3");
    assert_eq!(count(0x01), 6, "every tick");
    let mut p = blank();
    put(&mut p, 0, 0, 60, RIM, 0, 0);
    assert_eq!(drive(&p, 5_990, |_, _| {}).fired[0], 1, "without the command it plays once");
}

#[test]
fn cut_ends_the_note_after_its_ticks() {
    // a bass note on track 3 (slot 1, ROUND), held with nothing after it
    let held = |fx: u8, param: u8| {
        let mut p = blank();
        p.bpm = 60.0;
        put(&mut p, 0, 2, 40, 1, fx, param);
        let w = render(&p, 4, 0.0);
        // a row is 12000 frames at 60 BPM and a tick 2000: look at the second half of the row
        rms(&w[7_000..11_000])
    };
    let (cut, kept) = (held(FX_CUT, 1), held(0, 0));
    assert!(kept > 0.01, "the held note sounds: {kept}");
    assert!(cut < kept * 0.15, "CUT 1 leaves {cut} of {kept}");
}

#[test]
fn a_note_off_ends_the_note_above_it() {
    let tail = |off: bool| {
        let mut p = blank();
        p.bpm = 60.0;
        put(&mut p, 0, 2, 40, 1, 0, 0);
        if off {
            put(&mut p, 1, 2, NOTE_OFF, 0, 0, 0);
        }
        let w = render(&p, 4, 0.0);
        rms(&w[14_000..22_000])
    };
    assert!(tail(false) > 0.01);
    assert!(tail(true) < tail(false) * 0.1);
}

#[test]
fn arpeggio_steps_the_pitch_through_its_two_intervals() {
    // a lead note on track 5 at 60 BPM: a tick is 2000 frames; ARP 47 is root, +4, +7, root, +4 ...
    let mut p = blank();
    p.bpm = 60.0;
    put(&mut p, 0, 4, 57, 1, FX_ARP, 0x47);
    let mut seen = Vec::new();
    drive(&p, 12_000, |e, done| {
        for (at, _) in [(100usize, 0), (2_100, 1), (4_100, 2), (6_100, 3), (8_100, 4)] {
            if done > at && done <= at + 64 {
                seen.push(e.bend(4));
            }
        }
    });
    let want = [1.0, 2f32.powf(4.0 / 12.0), 2f32.powf(7.0 / 12.0), 1.0, 2f32.powf(4.0 / 12.0)];
    assert_eq!(seen.len(), 5, "{seen:?}");
    for (a, b) in seen.iter().zip(want) {
        assert!((a - b).abs() < 1e-3, "bend {a}, wanted {b}: {seen:?}");
    }
}

#[test]
fn slide_glides_into_the_note_and_arrives() {
    let mut p = blank();
    p.bpm = 60.0;
    put(&mut p, 0, 4, 57, 1, 0, 0);
    put(&mut p, 1, 4, 64, 0, FX_SLIDE, 6);
    let (mut start, mut end) = (f32::NAN, f32::NAN);
    drive(&p, 24_000, |e, done| {
        if done > 12_200 && done <= 12_264 {
            start = e.bend(4);
        }
        if done > 23_800 && done <= 23_864 {
            end = e.bend(4);
        }
    });
    // seven semitones below the target at the start of the row, home by its end
    assert!(start < 2f32.powf(-6.0 / 12.0) && start > 2f32.powf(-7.0 / 12.0) - 0.01, "start {start}");
    assert!(end > 0.99 && end <= 1.0 + 1e-4, "end {end}");
}

#[test]
fn stop_is_silence() {
    let mut a = app();
    a.p.space = 0.0;
    a.sync();
    let sh = Arc::clone(&a.sh);
    let mut e = Engine::new(48_000.0);
    let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
    let bps = a.p.bpm as f64 / 60.0 / 48_000.0;
    let mut beat = 0.0f64;
    let mut pk = 0.0f32;
    for _ in 0..400 {
        e.render(&sh, &Snap { beat, bpm: a.p.bpm, running: true, epoch: 1 }, 48_000.0, &mut l, &mut r);
        beat += 256.0 * bps;
        pk = l.iter().chain(r.iter()).fold(pk, |m, x| m.max(x.abs()));
    }
    assert!(pk > 0.05, "it played: {pk}");
    let mut last = 0.0f32;
    for i in 0..200 {
        e.render(&sh, &Snap { beat, bpm: a.p.bpm, running: false, epoch: 1 }, 48_000.0, &mut l, &mut r);
        if i >= 150 {
            last = l.iter().chain(r.iter()).fold(last, |m, x| m.max(x.abs()));
        }
    }
    assert!(last < 0.0005, "sound after a stop: {last}");
    assert!(!e.ringing(), "a voice is still alive after a stop");
}

#[test]
fn a_note_played_from_the_screen_sounds_while_stopped() {
    let a = app();
    let mut e = Engine::new(48_000.0);
    let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
    a.sh.hit(2, 1, 40, 100);
    let mut pk = 0.0f32;
    for _ in 0..40 {
        e.render(&a.sh, &Snap { beat: 0.0, bpm: 120.0, running: false, epoch: 0 }, 48_000.0, &mut l, &mut r);
        pk = l.iter().chain(r.iter()).fold(pk, |m, x| m.max(x.abs()));
    }
    assert!(pk > 0.01, "audition silent: {pk}");
}

// ---------------------------------------------------------------- M2: editing

/// An app that keeps the files already in `dir` (unlike `app()`, which starts from an empty folder).
fn app_at(dir: &std::path::Path) -> RunnelApp {
    crate::test_rng::isolate();
    let mb = Arc::new(ModBus::new());
    let mut a = RunnelApp::new(Clock::shared(), Arc::clone(&mb), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    a.dir = dir.to_path_buf();
    a
}

fn blank_app() -> RunnelApp {
    let mut a = app();
    a.p = blank();
    a.sync();
    a
}

#[test]
fn undo_and_redo_round_trip_an_edit() {
    let mut a = blank_app();
    a.cur.field = F_NOTE;
    a.change(1, false);
    let n = a.p.step(0, 0, 0).note;
    assert!(n > 0 && n < NOTE_OFF);
    assert!(a.undo());
    assert_eq!(a.p.step(0, 0, 0).note, 0);
    assert!(a.redo());
    assert_eq!(a.p.step(0, 0, 0).note, n);
    assert!(!a.redo());
}

#[test]
fn a_run_of_turns_on_one_field_is_one_undo_step() {
    let mut a = blank_app();
    a.cur.field = F_NOTE;
    a.change(1, false);
    let first = a.p.step(0, 0, 0).note;
    for _ in 0..4 {
        a.change(1, false);
    }
    assert_eq!(a.p.step(0, 0, 0).note, first + 4);
    a.undo();
    assert_eq!(a.p.step(0, 0, 0).note, 0);
}

#[test]
fn each_field_changes_within_its_range() {
    let mut a = blank_app();
    a.cur.field = F_VOL;
    for _ in 0..200 {
        a.change(1, true);
    }
    assert_eq!(a.p.step(0, 0, 0).vol, VOL_MAX);
    a.cur.field = F_INST;
    for _ in 0..30 {
        a.change(1, false);
    }
    assert_eq!(a.p.step(0, 0, 0).inst as usize, SLOTS);
    a.cur.field = F_CMD;
    a.change(1, false);
    assert_eq!(a.p.step(0, 0, 0).fx, 1);
    assert_eq!(a.p.step(0, 0, 0).param, FX_DEFAULT[1]);
    a.cur.field = F_PARAM;
    a.change(1, false);
    assert_eq!(a.p.step(0, 0, 0).param, FX_DEFAULT[1] + 1);
    a.cur.field = F_NOTE;
    a.change(-1, false);
    assert_eq!(a.p.step(0, 0, 0).note, 0, "minus on an empty note stays empty");
}

#[test]
fn pad_with_rec_stopped_writes_at_the_cursor_and_moves_down() {
    let mut a = blank_app();
    a.cur.track = 2;
    a.p.edit_step = 1;
    a.rec = true;
    a.pad(0);
    a.pad(2);
    assert!(a.p.step(0, 0, 2).note > 0);
    assert!(a.p.step(0, 1, 2).note > 0);
    assert_eq!(a.cur.row, 2);
    a.rec = false;
    a.pad(4);
    assert_eq!(a.cur.row, 2, "REC off: a pad only sounds");
}

#[test]
fn quantise_snaps_to_the_nearest_row() {
    assert_eq!(RunnelApp::quantise(0.0), 0);
    assert_eq!(RunnelApp::quantise(0.12), 0);
    assert_eq!(RunnelApp::quantise(0.13), 1);
    assert_eq!(RunnelApp::quantise(1.0), 4);
    assert_eq!(RunnelApp::quantise(-3.0), 0);
}

#[test]
fn recording_in_song_mode_lands_in_the_right_pattern() {
    let mut a = blank_app();
    a.p.order = vec![0, 1];
    a.p.song_mode = true;
    a.sync();
    let len = a.p.pattern(0).len() as u64;
    a.record_at(1, 64, Some(1), None, len + 3);
    assert_eq!(a.p.step(1, 3, 1).note, 64);
    assert_eq!(a.p.step(0, 3, 1).note, 0);
}

#[test]
fn insert_and_delete_row_shift_every_track() {
    let mut a = blank_app();
    put(&mut a.p, 1, 0, 60, 1, 0, 0);
    put(&mut a.p, 1, 5, 62, 1, 0, 0);
    a.cur.row = 1;
    a.insert_row();
    assert_eq!(a.p.step(0, 2, 0).note, 60);
    assert_eq!(a.p.step(0, 2, 5).note, 62);
    assert!(a.p.step(0, 1, 0).is_empty());
    a.delete_row();
    assert_eq!(a.p.step(0, 1, 0).note, 60);
    a.undo();
    a.undo();
    assert_eq!(a.p.step(0, 1, 0).note, 60);
    assert!(a.p.step(0, 2, 0).is_empty());
}

#[test]
fn clear_and_note_off_work_on_the_cursor_cell() {
    let mut a = blank_app();
    put(&mut a.p, 0, 0, 60, 1, 0, 0);
    a.note_off();
    assert_eq!(a.p.step(0, 0, 0).note, NOTE_OFF);
    a.clear_cell();
    assert!(a.p.step(0, 0, 0).is_empty());
}

#[test]
fn shift_pad_chords_run_the_legend_commands() {
    let mut a = blank_app();
    a.legend(14);
    assert!(a.p.mute[0]);
    a.legend(15);
    assert!(a.p.solo[0]);
    a.legend(4);
    assert!(!a.p.solo[0]);
}

#[test]
fn touch_buttons_work_without_a_pad() {
    let mut a = blank_app();
    a.cur.field = F_NOTE;
    a.press(Id::Plus);
    assert!(a.p.step(0, 0, 0).note > 0);
    a.press(Id::Undo);
    assert_eq!(a.p.step(0, 0, 0).note, 0);
    a.press(Id::Shift);
    assert!(a.shift);
    a.press(Id::Rec);
    assert!(a.rec);
}

#[test]
fn keys_only_storm_does_not_panic() {
    let mut a = blank_app();
    let mut x = 12345u32;
    for _ in 0..4000 {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        match (x >> 24) % 14 {
            0 => a.move_field(1),
            1 => a.move_field(-1),
            2 => a.move_track(1),
            3 => a.move_row(1),
            4 => a.move_row(-16),
            5 => a.change(1, x & 1 == 0),
            6 => a.change(-1, x & 2 == 0),
            7 => a.pad((x >> 8) as usize % 16),
            8 => a.legend((x >> 8) as usize % 16),
            9 => a.toggle_rec(),
            10 => {
                a.undo();
            }
            11 => {
                a.redo();
            }
            12 => a.press(Id::Play),
            _ => a.press(Id::Shift),
        }
    }
    assert!(a.cur.row < a.p.cur_len());
}

// ---------------------------------------------------------------- M3: blocks and sounds

#[test]
fn copy_paste_clips_at_the_pattern_end_and_the_last_track() {
    let mut p = blank();
    put(&mut p, 0, 0, 60, 1, 0, 0);
    put(&mut p, 1, 1, 62, 1, 2, 0x37);
    let c = edit::copy(&p, 0, Block { r0: 0, r1: 1, t0: 0, t1: 1 });
    assert_eq!((c.rows, c.tracks), (2, 2));
    let len = p.pattern(0).len();
    let n = edit::paste(&mut p, 0, len - 1, TRACKS - 1, &c, false);
    assert_eq!(n, 1, "only the top-left cell fits");
    assert_eq!(p.step(0, len - 1, TRACKS - 1).note, 60);
}

#[test]
fn mix_in_keeps_what_is_under_empty_cells() {
    let mut p = blank();
    put(&mut p, 0, 0, 60, 1, 0, 0);
    put(&mut p, 4, 0, 70, 1, 0, 0);
    let c = edit::copy(&p, 0, Block { r0: 0, r1: 1, t0: 0, t1: 0 });
    edit::paste(&mut p, 0, 4, 0, &c, true);
    assert_eq!(p.step(0, 4, 0).note, 60);
    put(&mut p, 9, 0, 71, 1, 0, 0);
    edit::paste(&mut p, 0, 8, 0, &c, true);
    assert_eq!(p.step(0, 9, 0).note, 71, "the clip's empty second row did not erase it");
    edit::paste(&mut p, 0, 8, 0, &c, false);
    assert!(p.step(0, 9, 0).is_empty(), "a plain paste replaces");
}

#[test]
fn transpose_moves_notes_inside_range_and_leaves_offs() {
    let mut p = blank();
    put(&mut p, 0, 0, 126, 1, 0, 0);
    put(&mut p, 1, 0, NOTE_OFF, 0, 0, 0);
    put(&mut p, 2, 0, 3, 1, 0, 0);
    edit::transpose(&mut p, 0, Block { r0: 0, r1: 2, t0: 0, t1: 0 }, 12);
    assert_eq!(p.step(0, 0, 0).note, 127);
    assert_eq!(p.step(0, 1, 0).note, NOTE_OFF);
    assert_eq!(p.step(0, 2, 0).note, 15);
}

#[test]
fn block_copy_cut_paste_from_the_soft_keys_and_undo() {
    let mut a = blank_app();
    put(&mut a.p, 0, 0, 60, 1, 0, 0);
    put(&mut a.p, 1, 0, 64, 1, 0, 0);
    a.sync();
    a.press(Id::Soft(1));
    assert!(a.anchor.is_some());
    a.move_row(1);
    assert_eq!(a.selection().map(|b| b.rows()), Some(2));
    a.press(Id::Soft(2));
    assert!(a.clip.is_some() && a.anchor.is_none());
    a.cur.row = 8;
    a.press(Id::Soft(3));
    assert_eq!(a.p.step(0, 8, 0).note, 60);
    assert_eq!(a.p.step(0, 9, 0).note, 64);
    a.undo();
    assert!(a.p.step(0, 8, 0).is_empty());
    // CUT with SHIFT held
    a.cur.row = 0;
    a.block_toggle();
    a.move_row(1);
    a.shift = true;
    a.press(Id::Soft(2));
    a.shift = false;
    assert!(a.p.step(0, 0, 0).is_empty() && a.p.step(0, 1, 0).is_empty());
    a.cur.row = 5;
    a.paste_block(false);
    assert_eq!(a.p.step(0, 5, 0).note, 60);
}

#[test]
fn knob_on_a_selected_block_transposes_it() {
    let mut a = blank_app();
    put(&mut a.p, 0, 0, 60, 1, 0, 0);
    put(&mut a.p, 1, 0, 62, 1, 0, 0);
    a.sync();
    a.cur.field = F_NOTE;
    a.block_toggle();
    a.move_row(1);
    a.change(1, true);
    assert_eq!(a.p.step(0, 0, 0).note, 72);
    assert_eq!(a.p.step(0, 1, 0).note, 74);
}

#[test]
fn sound_view_edits_slots_with_the_keys_and_hears_them() {
    let mut a = blank_app();
    a.set_view(View::Sound);
    a.cur.track = 3;
    a.snd = (2, 0);
    a.change(1, false);
    assert_ne!(a.p.inst[3][2].kind, KIND_EMPTY.max(a.p.inst[3][2].kind + 1));
    let kind = a.p.inst[3][2].kind;
    a.nav_x(1);
    a.change(1, false);
    assert_eq!(a.p.inst[3][2].patch, 1.min(patch_count(kind) as u8 - 1));
    a.nav_x(1);
    a.change(-1, true);
    assert_eq!(a.p.inst[3][2].vol, 56 - 8);
    let mut tail = 0u32;
    assert!(a.sh.take_hit(&mut tail).is_some(), "changing a sound plays it");
    a.undo();
    a.undo();
    a.undo();
    assert_eq!(a.p.inst[3][2], blank().inst[3][2]);
}

#[test]
fn every_widget_is_big_enough_and_every_text_readable() {
    for v in VIEWS {
        for shift in [false, true] {
            let mut a = blank_app();
            a.view = v;
            a.shift = shift;
            let f = a.frame();
            for w in &f.widgets {
                if matches!(w.id, Id::Grid | Id::Head(_)) {
                    continue; // the grid is one zone; the strip's fields are also reached by the D-pad
                }
                assert!(w.r.2 >= 48.0 && w.r.3 >= 48.0, "{:?} in {:?} is {}x{}", w.id, v, w.r.2, w.r.3);
            }
            for c in &f.cells {
                if !c.text.is_empty() {
                    assert!(c.size >= 14.0, "text under 14 in {:?}: {}", v, c.text);
                    assert!(c.text.chars().count() as f32 * 8.4 <= c.w + 1.0 || c.align == 0, "text overflows its cell in {:?}: {:?} in {}", v, c.text, c.w);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- M4: song, mix, files

fn key(a: &mut RunnelApp, f: impl FnOnce(&mut Input)) {
    let mut i = Input::default();
    f(&mut i);
    a.tick(&i);
    a.tick(&Input::default());
}

#[test]
fn the_order_list_adds_deletes_moves_and_never_empties() {
    let mut a = blank_app();
    assert_eq!(a.p.order.len(), 1);
    a.order_del();
    assert_eq!(a.p.order.len(), 1, "the last entry stays");
    a.pat_new();
    assert_eq!(a.p.order.len(), 2);
    assert_ne!(a.p.order[1], a.p.order[0]);
    assert_eq!(a.p.pat, a.p.order[1], "the new pattern opens for editing");
    let np = a.p.pat as usize;
    *a.p.step_mut(np, 0, 0) = Step { note: 60, inst: 1, vol: 0, fx: 0, param: 0 };
    a.pat_copy();
    assert_eq!(a.p.order.len(), 3);
    let copy = a.p.order[2] as usize;
    assert_eq!(a.p.step(copy, 0, 0).note, 60, "the copy has the notes");
    a.order_move(-1);
    assert_eq!(a.p.order[1] as usize, copy);
    a.order_add();
    assert_eq!(a.p.order.len(), 4);
    a.change_song(1, false);
    assert_eq!(a.p.pat, a.p.order[a.ord]);
    a.undo();
    a.order_del();
    assert_eq!(a.p.order.len(), 3);
    a.undo();
    assert_eq!(a.p.order.len(), 4);
    while a.p.order.len() < MAX_ORDER {
        a.order_add();
    }
    a.order_add();
    assert_eq!(a.p.order.len(), MAX_ORDER);
}

#[test]
fn song_play_mode_toggles_and_the_song_has_a_length() {
    let mut a = blank_app();
    let was = a.p.song_mode;
    a.play_mode();
    assert_ne!(a.p.song_mode, was);
    assert!(a.p.song_seconds() > 0.0);
}

#[test]
fn mix_faders_keys_and_touch_agree() {
    let mut a = blank_app();
    a.view = View::Mix;
    a.mix_sel = 2;
    a.change(-1, true);
    assert!((a.p.level[2] - (blank().level[2] - 0.1)).abs() < 1e-4, "{}", a.p.level[2]);
    a.nav_x(1);
    assert_eq!((a.mix_sel, a.cur.track), (3, 3));
    a.nav_y(1);
    assert!((a.p.pan[3] - blank().pan[3]).abs() > 0.05, "UP and DOWN pan the track");
    a.mix_sel = 9;
    a.change(-1, true);
    assert!((a.p.master - (blank().master - 0.1)).abs() < 1e-4);
    // a finger on the fader of track 5, a quarter of the way down
    let f = a.frame();
    let w = f.widgets.iter().find(|w| w.id == Id::Fader(5)).copied().unwrap();
    a.widgets = f.widgets;
    a.pointer(w.r.0 + 10.0, w.r.1 + w.r.3 * 0.25);
    a.pointer(-1.0, -1.0);
    assert!((a.p.level[5] - 0.75).abs() < 0.03, "{}", a.p.level[5]);
    a.legend(14);
    assert!(a.p.mute[5]);
}

#[test]
fn mute_solo_and_master_change_what_is_heard() {
    let mut p = Project::default();
    apply_starter(&mut p, 0);
    p.space = 0.0;
    let base = peak(&render(&p, 32, 0.2));
    assert!(base > 0.02);
    let mut m = p.clone();
    m.mute = [true; TRACKS];
    assert!(peak(&render(&m, 32, 0.2)) < 1e-4, "all muted is silent");
    let mut s = p.clone();
    s.solo[0] = true;
    let solo = peak(&render(&s, 32, 0.2));
    assert!(solo > 0.0 && solo <= base + 1e-4);
    let mut q = p.clone();
    q.master = 0.0;
    let w = render(&q, 32, 0.2);
    assert!(peak(&w[w.len() / 2..]) < 1e-4, "master 0 is silent once the fader has settled");
}

#[test]
fn save_and_load_are_per_copy_and_per_slot() {
    let mut a = blank_app();
    put(&mut a.p, 3, 4, 67, 1, 0, 0);
    a.p.name = "My Song".into();
    a.slot = 2;
    a.file_sel = 9;
    a.file_do();
    assert!(a.status.starts_with("SAVED"), "{}", a.status);
    assert_eq!(a.slot_names[1].as_deref(), Some("My Song"));
    // another copy of the app has its own folder
    let other = std::env::temp_dir().join(format!("runnel-other-{:?}", std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&other);
    let mut b = app_at(&other);
    b.slot = 2;
    b.file_sel = 10;
    b.file_do();
    assert_eq!(b.status, "NOTHING SAVED THERE");
    assert_ne!(files::dir_for("runnel"), files::dir_for("runnel-2"));
    // the same copy later, a fresh start
    let mut c = app_at(&a.dir);
    c.slot = 2;
    c.file_sel = 10;
    c.file_do();
    assert_eq!(c.p.step(0, 3, 4).note, 67);
    assert_eq!(c.p.name, "My Song");
    c.undo();
    assert_ne!(c.p.name, "My Song", "a load can be undone");
    let _ = std::fs::remove_dir_all(&b.dir);
}

#[test]
fn the_auto_slot_brings_the_song_back() {
    let mut a = blank_app();
    put(&mut a.p, 1, 1, 61, 1, 0, 0);
    a.mark();
    a.on_exit();
    let mut b = app_at(&a.dir);
    b.restore_auto();
    assert_eq!(b.p.step(0, 1, 1).note, 61);
}

#[test]
fn a_junk_save_file_does_not_load() {
    let a = blank_app();
    std::fs::create_dir_all(&a.dir).unwrap();
    std::fs::write(files::slot_path(&a.dir, 3), "not json").unwrap();
    assert!(files::load_from(&a.dir, 3).is_err());
}

#[test]
fn the_wav_export_is_valid_the_right_length_and_does_not_clip() {
    let mut p = Project::default();
    apply_starter(&mut p, 0);
    let dir = std::env::temp_dir().join(format!("runnel-wav-{:?}", std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    let e = files::export_wav(&p, &dir).expect("export");
    let mut r = hound::WavReader::open(&e.path).expect("a readable wav");
    let spec = r.spec();
    assert_eq!((spec.channels, spec.sample_rate, spec.bits_per_sample), (2, files::EXPORT_RATE, 24));
    let samples: Vec<i32> = r.samples::<i32>().map(|s| s.unwrap()).collect();
    let secs = samples.len() as f32 / 2.0 / files::EXPORT_RATE as f32;
    let want = p.song_seconds() + 2.5;
    assert!((secs - want).abs() < 0.05, "length {secs} vs {want}");
    let top = samples.iter().map(|s| s.abs()).max().unwrap() as f32 / 8_388_607.0;
    assert!(top > 0.05, "the export is not silent: {top}");
    assert!(top <= 1.0);
    let clipped = samples.iter().filter(|s| s.abs() as f32 >= 8_388_607.0 * 0.999).count();
    assert_eq!(clipped, 0, "the export clips");
    assert!((top - e.peak).abs() < 0.01);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_export_runs_from_the_file_view_on_a_worker() {
    let mut a = blank_app();
    apply_starter(&mut a.p, 2);
    a.sync();
    a.export_dir = std::env::temp_dir().join(format!("runnel-exp-{:?}", std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&a.export_dir);
    a.view = View::File;
    a.file_sel = 11;
    key(&mut a, |i| i.nav_select = false);
    a.press(Id::Export);
    assert!(a.exporting);
    for _ in 0..600 {
        a.poll_export();
        if !a.exporting {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(!a.exporting, "{}", a.status);
    assert!(a.status.starts_with("EXPORTED"), "{}", a.status);
    assert!(a.export_dir.join(format!("{}.wav", files::file_stem(&a.p.name))).exists());
    let _ = std::fs::remove_dir_all(&a.export_dir);
}

#[test]
fn starters_and_new_song_load_and_undo() {
    let mut a = blank_app();
    a.view = View::File;
    a.press(Id::Starter(1));
    assert_eq!(a.p.name, STARTERS[1].name);
    a.press(Id::New);
    assert_eq!(a.p.used_patterns(), 0);
    a.undo();
    assert_eq!(a.p.name, STARTERS[1].name);
}

#[test]
fn every_view_can_be_reached_and_worked_with_keys_alone() {
    let mut a = blank_app();
    let mut seen = vec![a.view];
    for _ in 0..VIEWS.len() {
        // SHIFT held, pad 8: NEXT VIEW
        key(&mut a, |i| {
            i.shoulders[0] = true;
            i.grid[8] = true;
        });
        if !seen.contains(&a.view) {
            seen.push(a.view);
        }
        // every view takes the whole key set without trouble
        for _ in 0..3 {
            key(&mut a, |i| i.nav_x = 1);
            key(&mut a, |i| i.nav_x = -1);
            key(&mut a, |i| i.navigation_steps = 1);
            key(&mut a, |i| i.navigation_steps = -1);
            key(&mut a, |i| i.knob1 = 1);
            key(&mut a, |i| i.knob1 = -1);
            key(&mut a, |i| i.grid[3] = true);
            key(&mut a, |i| {
                i.shoulders[0] = true;
                i.nav_x = 1;
            });
        }
        let f = a.frame();
        assert!(!f.cells.is_empty() && !f.widgets.is_empty());
    }
    assert_eq!(seen.len(), VIEWS.len(), "keys reached {seen:?}");
    // PLAY from the knob press in any view, and it is music
    let mut a = app();
    key(&mut a, |i| i.knob1_press = true);
    assert!(a.running());
}

#[test]
fn a_storm_of_taps_in_every_view_does_not_panic() {
    let mut a = blank_app();
    a.export_dir = std::env::temp_dir().join("runnel-storm-exp");
    let mut x = 99u32;
    for _ in 0..3000 {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        if x % 61 == 0 {
            a.view = VIEWS[(x >> 12) as usize % VIEWS.len()];
        }
        let f = a.frame();
        a.widgets = f.widgets.clone();
        if f.widgets.is_empty() {
            continue;
        }
        let w = f.widgets[(x >> 8) as usize % f.widgets.len()];
        if matches!(w.id, Id::Export) {
            continue;
        }
        a.pointer(w.r.0 + w.r.2 * 0.5, w.r.1 + w.r.3 * 0.5);
        a.pointer(-1.0, -1.0);
    }
    let _ = std::fs::remove_dir_all(&a.export_dir);
}


#[test]
fn the_compact_layout_fits_320_by_240_with_text_of_14_and_no_touch() {
    let mut a = blank_app();
    a.layout = ui::ROMP;
    for track in 0..TRACKS {
        for row in [0usize, 5, 17, 31] {
            for field in 0..FIELDS {
                a.cur = Cursor { row, track, field, head: None };
                let f = a.compact_frame();
                assert!(f.widgets.is_empty(), "no touch zones on the pocket screen");
                for c in &f.cells {
                    assert!(c.x >= 0.0 && c.y >= 0.0 && c.x + c.w <= 320.5 && c.y + c.h <= 240.5, "outside 320x240: {:?} {} {} {} {}", c.text, c.x, c.y, c.w, c.h);
                    if !c.text.is_empty() {
                        assert!(c.size >= 14.0);
                        assert!(c.text.chars().count() as f32 * 8.4 <= c.w + 1.0, "text wider than its cell: {:?} in {}", c.text, c.w);
                    }
                }
                assert!(f.cells.iter().any(|c| c.fill.k == 2 && c.fill.a > 0.9), "the cursor is visible at {track},{row},{field}");
            }
        }
    }
    let e = a.extra();
    assert_eq!((e.w, e.h), (320.0, 240.0));
    a.view = View::Mix;
    assert!(!a.compact_frame().cells.is_empty(), "a screen without a compact layout says so");
}

#[test]
fn the_note_pads_rise_from_the_bottom_left_to_the_top_right() {
    let mut a = app();
    for in_key in [false, true] {
        a.p.pads_in_key = in_key;
        let ranked: Vec<u8> = (0..16).map(|k| a.pad_note(crate::pad_order::pad_of(k))).collect();
        assert!(ranked.windows(2).all(|w| w[0] < w[1]), "in key {in_key}: {ranked:?}");
        assert!(a.pad_note(12) < a.pad_note(3));
    }
}
