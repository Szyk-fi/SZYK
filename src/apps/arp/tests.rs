use super::engine::*;
use super::*;
use crate::apps::kids_kit::Sound;
use crate::clock::Snap;

const SR: f32 = 48_000.0;

/// Runs the engine for `blocks` blocks of `frames` frames on a running transport at `bpm`; returns
/// (sample, event) for everything it emitted.
fn run(e: &mut Engine, bpm: f32, start_beat: f64, blocks: usize, frames: usize) -> Vec<(u64, Out)> {
    let mut out = Vec::new();
    let per = bpm as f64 / 60.0 / SR as f64;
    for b in 0..blocks {
        e.begin_block(Snap { beat: start_beat + (b * frames) as f64 * per, bpm, running: true, epoch: 1 }, SR);
        for i in 0..frames {
            let t = (b * frames + i) as u64;
            e.frame(i, &mut |o| out.push((t, o)));
        }
    }
    out
}

fn engine(notes: &[(u8, u8)]) -> Engine {
    let mut e = Engine::new(7);
    e.set = NoteSet::from_slice(notes);
    e.set.gen = 1;
    e
}

fn ons(v: &[(u64, Out)]) -> Vec<(u64, u8)> {
    v.iter().filter_map(|(t, o)| if let Out::On(n, _) = o { Some((*t, *n)) } else { None }).collect()
}
fn notes_of(v: &[(u64, Out)]) -> Vec<u8> {
    ons(v).into_iter().map(|x| x.1).collect()
}

#[test]
fn every_order_walks_the_chord_the_way_it_is_named() {
    let seq = |order: u8, n: usize, k: usize| {
        let mut cur = 0;
        (0..k as u64).map(|i| order_index(order, i, n, 12345 + i as u32 * 7, &mut cur)).collect::<Vec<_>>()
    };
    assert_eq!(seq(0, 4, 6), [0, 1, 2, 3, 0, 1]);
    assert_eq!(seq(1, 4, 5), [3, 2, 1, 0, 3]);
    assert_eq!(seq(2, 4, 8), [0, 1, 2, 3, 2, 1, 0, 1], "up/down does not repeat the ends");
    assert_eq!(seq(3, 4, 7), [3, 2, 1, 0, 1, 2, 3]);
    assert_eq!(seq(4, 3, 7), [0, 1, 2, 2, 1, 0, 0], "ping-pong repeats the ends");
    assert_eq!(seq(8, 4, 4), [0, 3, 1, 2], "converge works in from both ends");
    assert_eq!(seq(9, 4, 4), [2, 1, 3, 0], "diverge is converge backwards");
    assert_eq!(seq(10, 4, 6), [0, 1, 0, 2, 0, 3], "thumb keeps the lowest note between the others");
    assert_eq!(seq(11, 4, 6), [0, 3, 1, 3, 2, 3], "pinky keeps the highest");
    let r = seq(5, 5, 200);
    assert!(r.iter().all(|i| *i < 5) && (0..5).all(|v| r.contains(&v)), "random covers the whole chord");
    let w = seq(12, 5, 200);
    assert!(w.windows(2).all(|p| (p[0] as i32 - p[1] as i32).abs() <= 1), "walk moves one place at a time");
    assert_eq!(seq(0, 1, 3), [0, 0, 0], "one note");
}

#[test]
fn scale_lock_moves_by_degrees_and_lands_on_the_scale() {
    let major = crate::app::music_scales::intervals(1);
    assert_eq!(lift(60, 0, Some((major, 0))), 60);
    assert_eq!(lift(61, 0, Some((major, 0))), 60, "C# snaps down to C (a tie goes down)");
    assert_eq!(lift(60, 2, Some((major, 0))), 64, "two degrees up from C is E");
    assert_eq!(lift(60, -1, Some((major, 0))), 59);
    assert_eq!(lift(60, 7, Some((major, 0))), 72, "seven degrees is an octave");
    assert_eq!(lift(62, 1, Some((major, 2))), 64, "D major: E is a degree above D");
    assert_eq!(lift(60, 3, None), 63, "no scale: semitones");
}

#[test]
fn sixteenths_land_on_exact_samples_and_the_gate_sets_the_length() {
    let mut e = engine(&[(60, 100)]);
    e.cfg.gate = 50;
    let ev = run(&mut e, 120.0, 0.0, 200, 256);
    let on = ons(&ev);
    // 120 bpm, 1/16 = 6000 samples
    assert_eq!(on[0].0, 0);
    for w in on.windows(2) {
        assert_eq!(w[1].0 - w[0].0, 6000);
    }
    let off: Vec<u64> = ev.iter().filter_map(|(t, o)| matches!(o, Out::Off(_)).then_some(*t)).collect();
    assert_eq!(off[0], 3000, "50% of a step");
}

#[test]
fn up_plays_the_chord_low_to_high_and_octaves_stack() {
    let mut e = engine(&[(67, 100), (60, 100), (64, 100)]);
    e.cfg.octaves = 2;
    let v = notes_of(&run(&mut e, 120.0, 0.0, 200, 256));
    assert_eq!(&v[..8], [60, 64, 67, 72, 76, 79, 60, 64]);
    let mut e = engine(&[(67, 100), (60, 100), (64, 100)]);
    e.cfg.order = ORDER_ASPLAYED;
    let v = notes_of(&run(&mut e, 120.0, 0.0, 120, 256));
    assert_eq!(&v[..4], [67, 60, 64, 67], "as played keeps the order the keys went down");
}

#[test]
fn chord_order_plays_every_note_at_once_and_octave_shift_moves_it() {
    let mut e = engine(&[(60, 100), (64, 100), (67, 100)]);
    e.cfg.order = ORDER_CHORD;
    e.cfg.oct_shift = 1;
    let ev = run(&mut e, 120.0, 0.0, 10, 256);
    let first: Vec<u8> = ev.iter().filter(|(t, _)| *t == 0).filter_map(|(_, o)| if let Out::On(n, _) = o { Some(*n) } else { None }).collect();
    assert_eq!(first, [72, 76, 79]);
}

#[test]
fn rests_skips_and_ties_do_what_they_say() {
    // rest: a step of time, no note
    let mut e = engine(&[(60, 100)]);
    e.lanes.rlen = 4;
    e.lanes.r[1].kind = Kind::Rest;
    let on = ons(&run(&mut e, 120.0, 0.0, 100, 256));
    assert_eq!(on[1].0 - on[0].0, 12_000, "a rest keeps its time");
    // skip: no time at all
    let mut e = engine(&[(60, 100)]);
    e.lanes.rlen = 4;
    e.lanes.r[1].kind = Kind::Skip;
    let on = ons(&run(&mut e, 120.0, 0.0, 100, 256));
    assert_eq!(on[1].0 - on[0].0, 6000, "a skipped step is jumped over");
    // tie: the note holds into the next step and is not struck again when the pitch repeats
    let mut e = engine(&[(60, 100)]);
    e.lanes.rlen = 2;
    e.lanes.r[0].tie = true;
    let ev = run(&mut e, 120.0, 0.0, 120, 256);
    let on = ons(&ev);
    assert!(on.len() >= 2);
    assert_eq!(on[1].0 - on[0].0, 12_000, "the tied note is not retriggered on the second step");
    let off: Vec<u64> = ev.iter().filter_map(|(t, o)| matches!(o, Out::Off(_)).then_some(*t)).collect();
    assert!(off[0] > 6000, "and it is held beyond its own step: {}", off[0]);
}

#[test]
fn ratchets_repeat_inside_the_step_and_probability_thins_a_step_out() {
    let mut e = engine(&[(60, 100)]);
    e.lanes.rlen = 1;
    e.lanes.r[0].ratchet = 3;
    let on = ons(&run(&mut e, 120.0, 0.0, 40, 256));
    assert_eq!(on[1].0 - on[0].0, 2000);
    assert_eq!(on[3].0 - on[0].0, 6000, "three hits to a step");
    let mut e = engine(&[(60, 100)]);
    e.lanes.rlen = 1;
    e.lanes.r[0].prob = 50;
    let n = ons(&run(&mut e, 240.0, 0.0, 1500, 256)).len();
    let total = 1500 * 256 / 3000;
    assert!(n > total / 3 && n < total * 2 / 3, "about half of {total} played: {n}");
    let mut e = engine(&[(60, 100)]);
    e.lanes.rlen = 1;
    e.lanes.r[0].prob = 0;
    assert!(ons(&run(&mut e, 240.0, 0.0, 200, 256)).is_empty(), "0% never plays");
}

#[test]
fn the_pitch_lane_runs_at_its_own_length_so_16_against_5_takes_80_steps() {
    let mut e = engine(&[(60, 100)]);
    e.lanes.rlen = 4;
    e.lanes.plen = 3;
    for (i, s) in [0i8, 5, 7].iter().enumerate() {
        e.lanes.p[i].semi = *s;
    }
    let v = notes_of(&run(&mut e, 120.0, 0.0, 200, 256));
    assert_eq!(&v[..7], [60, 65, 67, 60, 65, 67, 60], "three pitch steps cycle across any rhythm");
    // and with a rest in a 4 step rhythm the pitch lane still advances on that step
    let mut e = engine(&[(60, 100)]);
    e.lanes.rlen = 4;
    e.lanes.plen = 3;
    e.lanes.r[3].kind = Kind::Rest;
    for (i, s) in [0i8, 5, 7].iter().enumerate() {
        e.lanes.p[i].semi = *s;
    }
    let v = notes_of(&run(&mut e, 120.0, 0.0, 200, 256));
    assert_eq!(&v[..6], [60, 65, 67, 65, 67, 60], "step 4 is a rest, the pitch step under it is used up");
}

#[test]
fn pitch_picks_choose_chord_notes_and_swing_delays_odd_steps() {
    let mut e = engine(&[(60, 100), (64, 100), (67, 100)]);
    e.lanes.rlen = 2;
    e.lanes.plen = 2;
    e.lanes.p[0].pick = 3;
    e.lanes.p[1].pick = 1;
    assert_eq!(&notes_of(&run(&mut e, 120.0, 0.0, 120, 256))[..4], [67, 60, 67, 60]);
    let mut e = engine(&[(60, 100)]);
    e.cfg.swing = 75;
    let on = ons(&run(&mut e, 120.0, 0.0, 120, 256));
    assert_eq!(on[1].0 - on[0].0, 9000, "75% swing puts the second step at three quarters of the pair");
    assert_eq!(on[2].0 - on[0].0, 12_000, "and the pair still takes two steps");
}

#[test]
fn humanize_only_ever_delays_and_stays_small() {
    let mut e = engine(&[(60, 100)]);
    e.cfg.human = 100;
    let on = ons(&run(&mut e, 120.0, 0.0, 400, 256));
    let mut late = 0;
    for (i, (t, _)) in on.iter().enumerate() {
        let nominal = i as u64 * 6000;
        assert!(*t >= nominal && *t - nominal <= 960, "step {i} at {t}");
        late += u64::from(*t > nominal);
    }
    assert!(late as usize > on.len() / 2, "most steps move");
}

#[test]
fn scale_lock_applies_to_the_notes_played() {
    let mut e = engine(&[(61, 100)]);
    e.cfg.scale = 2; // major
    e.cfg.root = 0;
    let v = notes_of(&run(&mut e, 120.0, 0.0, 30, 256));
    assert_eq!(v[0], 60, "C# is pulled onto the scale");
    e.lanes.p[0].semi = 1;
    e.lanes.plen = 1;
    let v = notes_of(&run(&mut e, 120.0, 10.0, 30, 256));
    assert!(v.iter().all(|n| *n == 62), "one degree above C is D, not C#: {v:?}");
}

#[test]
fn arp_off_passes_the_notes_straight_through_and_letting_go_releases() {
    let mut e = engine(&[(60, 100), (64, 90)]);
    e.cfg.on = false;
    let ev = run(&mut e, 120.0, 0.0, 4, 128);
    assert_eq!(ev.iter().filter(|(_, o)| matches!(o, Out::On(..))).count(), 2);
    e.set = NoteSet::empty();
    e.set.gen = 2;
    let ev = run(&mut e, 120.0, 0.0, 4, 128);
    assert_eq!(ev.iter().filter(|(_, o)| matches!(o, Out::Off(_))).count(), 2);
    assert!(!e.busy());
}

#[test]
fn letting_go_of_the_chord_stops_the_arp_and_releases_a_tied_note() {
    let mut e = engine(&[(60, 100)]);
    e.lanes.rlen = 1;
    e.lanes.r[0].tie = true;
    run(&mut e, 120.0, 0.0, 40, 256);
    assert!(e.busy());
    e.set = NoteSet::empty();
    e.set.gen = 2;
    let ev = run(&mut e, 120.0, 100.0, 4, 256);
    assert!(ev.iter().any(|(_, o)| matches!(o, Out::Off(60))));
    assert!(ons(&ev).is_empty());
    assert!(!e.busy());
}

#[test]
fn a_free_running_arp_starts_on_its_first_step_at_its_own_tempo() {
    let mut e = engine(&[(60, 100)]);
    e.cfg.shared = false;
    e.cfg.tempo = 60.0;
    // the shared transport is stopped and at another tempo: it plays no part
    let mut out = Vec::new();
    for b in 0..400usize {
        e.begin_block(Snap { beat: 9.0, bpm: 200.0, running: false, epoch: 0 }, SR);
        for i in 0..256 {
            e.frame(i, &mut |o| out.push(((b * 256 + i) as u64, o)));
        }
    }
    let on = ons(&out);
    assert_eq!(on[0].0, 0);
    assert_eq!(on[1].0, 12_000, "1/16 at 60 bpm is 12000 samples");
}

#[test]
fn a_joining_chord_waits_for_the_grid_and_the_locked_beat_is_the_transports() {
    let mut e = Engine::new(3);
    // transport running, chord arrives half way through a step
    let per = 120.0 / 60.0 / SR as f64;
    let mut out = Vec::new();
    for b in 0..100usize {
        if b == 10 {
            e.set = NoteSet::from_slice(&[(60, 100)]);
            e.set.gen = 1;
        }
        e.begin_block(Snap { beat: 1.01 + (b * 100) as f64 * per, bpm: 120.0, running: true, epoch: 1 }, SR);
        for i in 0..100 {
            e.frame(i, &mut |o| out.push(((b * 100 + i) as u64, o)));
        }
    }
    let on = ons(&out);
    let beat_at = |t: u64| 1.01 + t as f64 * per;
    let b = beat_at(on[0].0) * 4.0;
    assert!((b - b.round()).abs() < 0.01, "the first note lands on the 16th grid: {b}");
    assert!(on[0].0 >= 1000, "after the chord came in");
}

#[test]
fn the_pattern_file_round_trips_and_bad_numbers_are_pulled_into_range() {
    let mut l = Lanes::init();
    l.rlen = 11;
    l.plen = 5;
    l.r[3] = RStep { kind: Kind::Skip, tie: false, vel: 33, gate: 40, ratchet: 4, prob: 70 };
    l.r[4].tie = true;
    l.p[2] = PStep { pick: 3, semi: -7 };
    let json = serde_json::to_string(&pattern::Saved::of("x", &l)).unwrap();
    let back: pattern::Saved = serde_json::from_str(&json).unwrap();
    assert_eq!(back.lanes(), l);
    let bad = json.replace("\"rlen\":11", "\"rlen\":200").replace("\"v\":33", "\"v\":0");
    let back: pattern::Saved = serde_json::from_str(&bad).unwrap();
    let l2 = back.lanes();
    assert_eq!(l2.rlen, 64);
    assert_eq!(l2.r[3].vel, 1);
}

fn app() -> Arp {
    Arp::new(Sound::detached(), None, None)
}

fn keys(notes: &[u8]) -> Input {
    let mut i = Input::default();
    for n in notes {
        i.midi_keys.0[*n as usize] = 100;
    }
    i
}

fn render(p: &mut Box<dyn crate::audio::AudioProcessor>, blocks: usize) -> f32 {
    let mut peak = 0.0f32;
    let mut buf = vec![0.0f32; 512 * 2];
    for _ in 0..blocks {
        buf.fill(0.0);
        p.process(&mut buf, 2, SR);
        peak = peak.max(buf.iter().fold(0.0, |a, x| a.max(x.abs())));
    }
    peak
}

#[test]
fn holding_keys_makes_sound_and_letting_go_is_silent_but_hold_keeps_it_going() {
    let mut a = app();
    a.sound.clock().start();
    let mut p = a.audio_processor().unwrap();
    a.tick(&keys(&[60, 64, 67]));
    assert!(render(&mut p, 30) > 0.01, "a held chord arpeggiates to the own voice");
    a.tick(&Input::default());
    render(&mut p, 400);
    assert!(render(&mut p, 20) < 0.001, "no hold: silence after the chord is let go");
    // hold
    let mut a = app();
    a.sound.clock().start();
    let mut p = a.audio_processor().unwrap();
    a.set_hold(true);
    a.tick(&keys(&[60, 64, 67]));
    a.tick(&Input::default());
    assert_eq!(a.shown.n, 3, "the chord stays latched");
    assert!(render(&mut p, 60) > 0.01 && render(&mut p, 20) > 0.01, "and keeps playing");
    assert!(a.needs_background_audio());
    // a new chord replaces it
    a.tick(&keys(&[50]));
    a.tick(&Input::default());
    assert_eq!((a.shown.n, a.shown.notes[0]), (1, 50));
    a.set_hold(false);
    assert_eq!(a.shown.n, 0);
}

#[test]
fn notes_go_to_any_instrument_on_the_note_bus_and_out_as_cv() {
    let bus = Arc::new(NoteBus::new());
    let slot = bus.declare_instrument("synth", "Synth").unwrap();
    let modbus = Arc::new(crate::modbus::ModBus::new());
    let plan = NoteCvPlan::declare(&modbus, "arp", NAME);
    let mut a = Arp::new(Sound::detached(), Some(Arc::clone(&bus)), None).with_cv(plan);
    a.sound.clock().start();
    let mut p = a.audio_processor().unwrap();
    while a.route.label() != "Synth" {
        a.edit(Row::Plays, 1);
    }
    a.tick(&keys(&[60]));
    let mut view = crate::note_bus::NoteView::default();
    let mut seen = 0;
    let inbox = bus.inbox(slot).unwrap();
    let gate = modbus.source_index("ARP: Gate Out").unwrap();
    let voct = modbus.source_index("ARP: V/Oct Out").unwrap();
    let mut gate_hi = false;
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..80 {
        p.process(&mut buf, 2, SR);
        inbox.poll(&mut view);
        seen += view.keys.iter().filter(|v| **v > 0).count();
        gate_hi |= modbus.peek_source(gate) > 0.5 || modbus.take_source_peak(gate) > 0.5;
        assert!(buf.iter().all(|v| *v == 0.0), "routed away: no own sound");
    }
    assert!(seen > 0, "the instrument heard the arpeggio");
    assert!(inbox.strike_total() > 3);
    assert!(gate_hi, "Gate Out goes high");
    assert!(modbus.peek_source(voct).abs() < 1e-6, "middle C is 0 V/Oct");
}

#[test]
fn notes_arriving_from_the_bus_play_it_like_a_keyboard() {
    // The registry hands bus notes to tick as midi keys: the same path as a MIDI keyboard.
    let mut a = app();
    a.tick(&keys(&[72]));
    assert_eq!((a.shown.n, a.shown.notes[0]), (1, 72));
}

#[test]
fn chord_memory_builds_a_chord_from_one_key_and_learns_a_new_shape() {
    let mut a = app();
    a.edit(Row::Chord, 1);
    a.tick(&keys(&[60]));
    assert_eq!(&a.shown.notes[..a.shown.n as usize], [60, 64, 67], "major");
    a.tick(&Input::default());
    // learn: C E A (an A minor first inversion shape rooted at the lowest key)
    a.edit(Row::Chord, -1);
    a.tick(&keys(&[60, 64, 69]));
    a.edit(Row::Learn, 1);
    assert_eq!(a.learned, [0, 4, 9]);
    a.tick(&Input::default());
    a.tick(&keys(&[50]));
    assert_eq!(&a.shown.notes[..a.shown.n as usize], [50, 54, 59]);
}

#[test]
fn learned_chords_and_patterns_are_saved_in_the_apps_own_folder() {
    let dir = std::env::temp_dir().join(format!("arp-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut a = Arp::new(Sound::detached(), None, Some(dir.clone()));
    a.tab = 1;
    a.touch_at(ui::center(ui::Hit::Col(2)).0, 100);
    assert!(a.dirty);
    a.edit(Row::Save, 1);
    assert!(a.bank[a.cur].user && a.bank[a.cur].name == "User 1");
    assert!(dir.join("patterns").join("User_1.json").is_file());
    a.touch_at(ui::center(ui::Hit::Col(3)).0, 100);
    a.release_touch();
    a.edit(Row::Save, 1);
    assert_eq!(a.bank.iter().filter(|n| n.user).count(), 1, "saving a user pattern overwrites it");
    // a fresh copy of the app finds it, with the edit
    let mut b = Arp::new(Sound::detached(), None, Some(dir.clone()));
    let i = b.bank.iter().position(|n| n.name == "User 1").unwrap();
    b.load_pattern(i);
    assert_eq!(b.lanes.r[2].vel, b.lanes.r[3].vel);
    assert_ne!(b.lanes.r[2].vel, 100);
    b.edit(Row::Delete, 1);
    assert!(!dir.join("patterns").join("User_1.json").exists());
    b.edit(Row::Delete, 1);
    assert_eq!(b.status, "FACTORY PATTERNS STAY");
    // learned chord survives
    b.tick(&keys(&[60, 67]));
    b.edit(Row::Learn, 1);
    let c = Arp::new(Sound::detached(), None, Some(dir.clone()));
    assert_eq!(c.learned, [0, 7]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_touch_editor_edits_every_lane_by_tap_and_drag() {
    let mut a = app();
    let at = |a: &mut Arp, h: ui::Hit| {
        let (x, y) = ui::center(h);
        a.touch_at(x, y);
        a.release_touch();
    };
    // STEP tab: tap cycles on -> rest -> tie -> skip -> on
    let step = |a: &mut Arp, c: usize| {
        at(a, ui::Hit::Col(c));
        (a.lanes.r[c].kind, a.lanes.r[c].tie)
    };
    assert_eq!(step(&mut a, 1), (Kind::Rest, false));
    assert_eq!(step(&mut a, 1), (Kind::On, true));
    assert_eq!(step(&mut a, 1), (Kind::Skip, false));
    assert_eq!(step(&mut a, 1), (Kind::On, false));
    // a drag paints the state of the first step across the others
    a.touch_at(ui::center(ui::Hit::Col(4)).0, 120);
    a.touch_at(ui::center(ui::Hit::Col(8)).0, 120);
    a.release_touch();
    assert!((4..=8).all(|c| a.lanes.r[c].kind == Kind::Rest), "drag fills the columns it crosses");
    assert_eq!(a.lanes.r[9].kind, Kind::On);
    // VEL: the height is the value
    at(&mut a, ui::Hit::Tab(1));
    let (x, _) = ui::center(ui::Hit::Col(0));
    a.touch_at(x, ui::GRID_Y + 20);
    a.release_touch();
    assert!(a.lanes.r[0].vel > 120);
    a.touch_at(x, ui::GRID_Y + ui::GRID_H - 16);
    a.release_touch();
    assert!(a.lanes.r[0].vel < 10);
    at(&mut a, ui::Hit::Tab(3));
    a.touch_at(x, ui::GRID_Y + 20);
    a.release_touch();
    assert!(a.lanes.r[0].ratchet >= 7, "{}", a.lanes.r[0].ratchet);
    at(&mut a, ui::Hit::Tab(4));
    a.touch_at(x, ui::GRID_Y + ui::GRID_H - 16);
    a.release_touch();
    assert!(a.lanes.r[0].prob <= 8, "{}", a.lanes.r[0].prob);
    // PITCH: up is plus, down is minus; its length is its own
    at(&mut a, ui::Hit::Tab(5));
    a.touch_at(x, ui::GRID_Y + 20);
    a.release_touch();
    assert!(a.lanes.p[0].semi >= 11, "{}", a.lanes.p[0].semi);
    a.touch_at(x, ui::GRID_Y + ui::GRID_H - 16);
    a.release_touch();
    assert!(a.lanes.p[0].semi <= -11, "{}", a.lanes.p[0].semi);
    at(&mut a, ui::Hit::LenDec);
    at(&mut a, ui::Hit::LenDec);
    assert_eq!((a.lanes.rlen, a.lanes.plen), (16, 14), "the pitch lane has its own length");
    at(&mut a, ui::Hit::Tab(6));
    a.touch_at(x, ui::GRID_Y + 20);
    a.release_touch();
    assert!(a.lanes.p[0].pick >= 7, "{}", a.lanes.p[0].pick);
    // lengths: preset steps, and pages
    at(&mut a, ui::Hit::Tab(0));
    at(&mut a, ui::Hit::LenPreset);
    assert_eq!(a.lanes.rlen, 24);
    at(&mut a, ui::Hit::LenPreset);
    at(&mut a, ui::Hit::LenPreset);
    at(&mut a, ui::Hit::LenPreset);
    assert_eq!(a.lanes.rlen, 64);
    at(&mut a, ui::Hit::PageNext);
    at(&mut a, ui::Hit::PageNext);
    at(&mut a, ui::Hit::PageNext);
    at(&mut a, ui::Hit::PageNext);
    assert_eq!(a.page, 3, "four pages of 16");
    at(&mut a, ui::Hit::Col(15));
    assert_eq!(a.lanes.r[63].kind, Kind::Rest, "page 4 column 16 is step 64");
    assert!(a.dirty);
    // steps beyond the length are not editable
    at(&mut a, ui::Hit::LenInc);
    at(&mut a, ui::Hit::LenInc);
    assert_eq!(a.lanes.rlen, 64);
}

#[test]
fn the_on_screen_keyboard_and_hold_button_play_the_arp() {
    let mut a = app();
    let (x, y) = ui::center(ui::Hit::Key(60));
    a.touch_at(x, y);
    a.tick(&Input::default());
    assert_eq!(a.shown.notes[0], 60);
    let (x, y) = ui::center(ui::Hit::Key(61));
    a.touch_at(x, y);
    a.tick(&Input::default());
    assert_eq!((a.shown.n, a.shown.notes[0]), (1, 61), "a black key is a key too");
    a.release_touch();
    a.tick(&Input::default());
    assert_eq!(a.shown.n, 0);
    let (x, y) = ui::center(ui::Hit::Hold);
    a.touch_at(x, y);
    a.release_touch();
    assert!(a.hold);
    // the geometry: every control answers where it draws
    for h in [ui::Hit::Tab(6), ui::Hit::PagePrev, ui::Hit::PageNext, ui::Hit::LenDec, ui::Hit::LenPreset, ui::Hit::LenInc, ui::Hit::Col(15), ui::Hit::Hold, ui::Hit::Clear, ui::Hit::Key(48), ui::Hit::Key(72), ui::Hit::Key(70)] {
        let (x, y) = ui::center(h);
        assert_eq!(ui::hit(x, y), h);
    }
}

#[test]
fn the_pads_play_the_scale_or_edit_the_steps() {
    let mut a = app();
    a.edit(Row::Scale, 1);
    a.edit(Row::Scale, 1); // Major / Ionian (1 = chromatic)
    let mut i = Input::default();
    i.grid[12] = true;
    i.grid[13] = true;
    i.pad_pressure[12] = 0.6;
    i.pad_pressure[13] = 0.6;
    a.tick(&i);
    assert_eq!(&a.shown.notes[..a.shown.n as usize], [48, 50], "bottom row: C D of the scale");
    a.tick(&Input::default());
    a.edit(Row::Pads, 1);
    let mut i = Input::default();
    i.grid[2] = true;
    a.tick(&i);
    assert_eq!(a.lanes.r[2].kind, Kind::Rest);
    assert_eq!(a.shown.n, 0, "in step mode the pads do not play");
    assert_eq!(a.grid_led_overlay()[2], PadColor::Off);
    assert_eq!(a.grid_led_overlay()[0], PadColor::Green);
}

#[test]
fn it_follows_the_shared_transport_and_stops_with_it() {
    let clock = Arc::new(Clock::new());
    clock.set_bpm(120.0);
    let mut a = Arp::new(Sound::detached_with_clock(Arc::clone(&clock)), None, None);
    let mut p = a.audio_processor().unwrap();
    a.tick(&keys(&[60]));
    assert_eq!(a.running(), Some(false));
    a.toggle_running();
    assert!(clock.running());
    let mut buf = vec![0.0f32; 1024];
    let mut peak = 0.0f32;
    for _ in 0..30 {
        p.process(&mut buf, 2, SR);
        clock.end_block(512, SR);
        peak = peak.max(buf.iter().fold(0.0, |m, x| m.max(x.abs())));
    }
    assert!(peak > 0.01);
    assert!(a.s.busy.load(Ordering::Relaxed));
    a.edit(Row::Sync, 1);
    assert_eq!(a.running(), None, "free: no transport to start");
}

#[test]
fn a_copy_remembers_its_settings_and_pattern_by_name() {
    let mut a = app();
    a.edit(Row::Order, 2);
    a.edit(Row::Rate, -1);
    a.edit(Row::Octaves, 1);
    a.edit(Row::Gate, 3);
    a.edit(Row::Swing, 4);
    a.edit(Row::Scale, 2);
    a.edit(Row::Pattern, 3);
    let saved = a.instance_params();
    assert!(saved.iter().all(|p| !p.label.is_empty()));
    let mut b = app();
    b.restore_params(&saved);
    for r in [Row::Order, Row::Rate, Row::Octaves, Row::Gate, Row::Swing, Row::Scale, Row::Pattern, Row::Sync, Row::Velocity, Row::Octave, Row::Humanize] {
        assert_eq!(a.value(r), b.value(r), "{r:?}");
    }
    assert_ne!(a.cur, 0);
    assert_eq!(b.cur, a.cur);
    assert_eq!(b.lanes, a.bank[a.cur].lanes);
}

#[test]
fn rows_shapes_and_settings_line_up_and_every_value_has_a_range() {
    let mut a = app();
    let rows = a.slint_rows();
    let shapes = a.slint_row_shapes();
    assert_eq!(rows.len(), shapes.len());
    for ((label, value, _), shape) in rows.iter().zip(&shapes) {
        assert!(!label.is_empty() && !value.is_empty());
        let numeric = value.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '+' || c == '-') && value.len() < 10;
        assert!(!(numeric && *shape == RowShape::Plain), "{label}={value} has no range");
    }
    assert_eq!(a.instrument_settings().len(), a.setting_shapes().len());
    // the dials are settings other apps can edit by the same label
    let SlintExtra::Rove(r) = a.slint_extra() else { panic!("the Rove screen") };
    let labels: Vec<String> = a.instrument_settings().into_iter().map(|s| s.label).collect();
    for d in &r.dials {
        assert!(labels.contains(&d.label), "{}", d.label);
    }
    let (px, w, h) = r.screen.map(|s| (s.0.len(), s.1, s.2)).unwrap();
    assert_eq!((w, h, px), (640, 360, 640 * 360 * 4));
    assert!(r.surface);
    assert!(crate::contract::hint_problems(&a.hint()).is_empty(), "{}", a.hint());
    // R1 opens the menu (no picture), and the hint changes with it
    a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert!(matches!(a.slint_extra(), SlintExtra::None));
    assert_eq!(a.hint(), crate::app::hints::MENU_OF_PLAY_APP);
    // the menu walks without panicking and every row edits both ways
    let n = a.rows().len();
    for i in 0..n {
        a.row = i;
        a.tick(&Input { knob2: 1, ..Default::default() });
        a.tick(&Input { knob2: -1, ..Default::default() });
    }
    assert!(a.slint_selected() < a.rows().len());
}

#[test]
fn no_row_text_is_too_long_for_the_menu_line() {
    let a = app();
    for (l, v, _) in a.slint_rows() {
        let px = l.chars().count() as f32 * 10.5 + v.chars().count() as f32 * 10.8 + 12.0;
        assert!(px < 690.0, "{l}: {v}");
    }
}

#[test]
fn the_audio_path_never_allocates_while_playing_a_dense_pattern() {
    use crate::apps::studio::tests::alloc_guard;
    let mut a = app();
    a.sound.clock().start();
    let mut p = a.audio_processor().unwrap();
    a.edit(Row::Order, 7); // chord order: the most events
    a.edit(Row::Humanize, 1);
    a.tick(&keys(&[60, 62, 64, 65, 67, 69, 71, 72]));
    a.lanes.r[0].ratchet = 8;
    a.push_lanes();
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..10 {
        p.process(&mut buf, 2, SR);
    }
    let n = alloc_guard::count(|| {
        for _ in 0..300 {
            p.process(&mut buf, 2, SR);
        }
    })
    .1;
    assert_eq!(n, 0, "allocator calls on the audio thread");
}

#[test]
fn the_screen_draws_every_tab_and_page_without_panicking() {
    let mut a = app();
    a.tick(&keys(&[60, 64, 67]));
    let mut fb = FrameBuffer::new();
    for tab in 0..7 {
        a.tab = tab;
        a.paint(&mut fb);
    }
    a.lanes.rlen = 64;
    a.page = 3;
    a.draw(&mut fb);
}

/// Writes raw RGBA pictures of the screen for a look by eye: `PORTAMAX_ARP_STILLS=<dir> cargo test arp_stills`.
#[test]
fn arp_stills() {
    let Ok(dir) = std::env::var("PORTAMAX_ARP_STILLS") else { return };
    let mut a = app();
    a.sound.clock().start();
    let mut p = a.audio_processor().unwrap();
    a.tick(&keys(&[60, 64, 67]));
    a.load_pattern(a.bank.iter().position(|n| n.name == "Poly 16 vs 5").unwrap());
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..7 {
        p.process(&mut buf, 2, SR);
    }
    for tab in [0usize, 1, 2, 3, 4, 5, 6] {
        a.tab = tab;
        let mut fb = FrameBuffer::new();
        a.paint(&mut fb);
        let px = crate::apps::kids_kit::frame_rgba(&fb);
        std::fs::write(format!("{dir}/tab{tab}.rgba"), px).unwrap();
    }
}
