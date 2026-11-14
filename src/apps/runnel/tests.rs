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
