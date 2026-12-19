//! The DJ screen: library, loading in the background, two decks playing.
use rove_device::{
    catalog,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-dj-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: vec![("rove_analog".into(), 1)],
    })
    .expect("worker")
}

fn peak(worker: &mut Worker, blocks: usize) -> f32 {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        worker.render(&mut l, &mut r);
        for s in l.iter().chain(&r) {
            assert!(s.is_finite());
            peak = peak.max(s.abs());
        }
    }
    peak
}

fn ok(worker: &mut Worker, command: Command) -> Snapshot {
    worker.apply(command);
    let snap = worker.snapshot();
    assert!(snap.error.is_none(), "{:?}", snap.error);
    snap
}

fn wav(seconds: f32, hz: f32) -> Vec<u8> {
    let rate = 44_100.0;
    let frames = (seconds * rate) as usize;
    pcm((0..frames)
        .map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / rate).sin())
        .collect())
}

/// A kick every beat at `bpm`, as a drum machine's: a sine sweeping down.
fn beats(seconds: f32, bpm: f32) -> Vec<u8> {
    let rate = 44_100.0;
    let period = (60.0 / bpm * rate) as usize;
    pcm((0..(seconds * rate) as usize)
        .map(|i| {
            let t = (i % period) as f32 / rate;
            let phase = std::f32::consts::TAU * (50.0 * t + 4.0 * (1.0 - (-t * 30.0).exp()));
            0.8 * phase.sin() * (-t * 12.0).exp()
        })
        .collect())
}

fn pcm(samples: Vec<f32>) -> Vec<u8> {
    let rate = 44_100u32;
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|&v| {
            let [a, b] = ((v * 32767.0) as i16).to_le_bytes();
            [a, b, a, b]
        })
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

#[test]
fn the_dj_loads_a_track_from_the_music_folder_and_plays_it() {
    let music = std::env::temp_dir().join(format!("rove-dj-music-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&music);
    std::fs::create_dir_all(music.join("house")).expect("music");
    std::fs::write(music.join("house").join("Tone A.wav"), wav(6.0, 110.0)).expect("wav");
    std::fs::write(music.join("Beat B.wav"), beats(12.0, 120.0)).expect("wav");
    std::fs::write(music.join("notes.txt"), b"not music").expect("txt");
    // The only test in this binary that sets it, so no other test races.
    std::env::set_var("ROVE_MUSIC", &music);
    let mut w = worker("dj");
    let snap = ok(&mut w, Command::OpenDj);
    let dj = snap.dj.expect("a DJ app joined the set");
    assert_eq!(snap.library.len(), 2, "{:?}", snap.library);
    assert_eq!(snap.library[0].0, "Beat B");
    assert_eq!(snap.library[1].0, "Tone A");
    for (deck, track) in [(0, 1), (1, 0)] {
        ok(
            &mut w,
            Command::DjLoad {
                deck,
                path: snap.library[track].1.clone(),
            },
        );
        let mut loaded = false;
        for _ in 0..1000 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            let snap = w.snapshot();
            if snap.decks.get(deck).is_some_and(|d| d.loaded) {
                loaded = true;
                break;
            }
        }
        assert!(loaded, "the track arrives");
    }
    // The beat track gets its grid: BPM, beats and bar lines in view, and
    // beat loops work on it.
    let b = &w.snapshot().decks[1];
    assert_eq!(b.bpm, 120.0);
    // The head sits on a beat line (which of four is the bar line is a
    // guess when every kick is the same).
    let beat = b.beat.expect("grid");
    assert!((beat - beat.round()).abs() < 0.01, "{beat}");
    let bars: Vec<f32> = b.beat_lines.iter().filter(|l| l.1).map(|l| l.0).collect();
    assert!(
        (16..=17).contains(&b.beat_lines.len()),
        "8 s across at 0.5 s a beat"
    );
    assert!((4..=5).contains(&bars.len()), "{bars:?}");
    assert!((bars[1] - bars[0] - 0.25).abs() < 1e-3, "a bar is 2 s of 8");
    ok(
        &mut w,
        Command::DjCommand {
            deck: 1,
            what: rove_runtime::dj_app::dj::BEAT_LOOP,
            value: 4.0,
        },
    );
    assert_eq!(w.snapshot().decks[1].loop_beats, 4.0);
    let snap = w.snapshot();
    let deck = &snap.decks[0];
    assert_eq!(deck.title, "Tone A");
    assert!((deck.duration - 6.0).abs() < 0.01);
    assert_eq!(deck.overview[0].len(), rove_device::dj::OVERVIEW);
    assert_eq!(deck.zoom[2].len(), rove_device::dj::ZOOM);
    // A 110 Hz tone is all low band; it has no beat to grid.
    assert!(
        deck.overview[0].iter().all(|&p| p > 0.4),
        "the tone fills the low band"
    );
    assert!(deck.overview[2].iter().all(|&p| p < 0.1), "and no highs");
    assert_eq!(deck.bpm, 0.0);
    assert!(deck.beat.is_none() && deck.beat_lines.is_empty());
    ok(
        &mut w,
        Command::DjControl {
            key: "crossfader".into(),
            value: -1.0,
        },
    );
    ok(
        &mut w,
        Command::DjCommand {
            deck: 0,
            what: rove_runtime::dj_app::dj::PLAY,
            value: 1.0,
        },
    );
    assert!(peak(&mut w, 375) > 0.3, "deck A plays");
    let snap = w.snapshot();
    assert!(
        (snap.decks[0].position - 1.0).abs() < 0.01,
        "{}",
        snap.decks[0].position
    );
    assert!(snap.decks[0].playing);
    // The zoom is centred on the play head: half before, half after, and
    // a second in, the first part is still before the track starts.
    let zoom = &snap.decks[0].zoom[0];
    assert!(zoom[0] == 0.0 && zoom[rove_device::dj::ZOOM / 2] > 0.4);
    ok(
        &mut w,
        Command::DjControl {
            key: "low_a".into(),
            value: -26.0,
        },
    );
    peak(&mut w, 40);
    assert!(
        peak(&mut w, 40) < 0.1,
        "the low kill takes out the 110 Hz tone"
    );
    assert_eq!(w.snapshot().decks[0].eq[2], -26.0);
    // The hardware pads: deck B in chop owns all sixteen, slice 1 top-left.
    use rove_device::{dj_pads, messages::DjPads, pads};
    ok(
        &mut w,
        Command::DjPads(Some(DjPads {
            base: 36,
            modes: [dj_pads::CUES, dj_pads::CHOP],
        })),
    );
    let top_left = pads::note(0, 36).expect("note");
    ok(
        &mut w,
        Command::NoteOn {
            key: top_left,
            velocity: 100,
        },
    );
    peak(&mut w, 4);
    let snap = w.snapshot();
    let b = &snap.decks[1];
    assert!(
        b.chop.is_some() && b.playing,
        "the pad cut and started deck B"
    );
    assert_eq!(b.slice_held, 1);
    assert_eq!(b.chop_bands[0].len(), 16);
    assert!(b.period > 0.49 && b.period < 0.51, "{}", b.period);
    let lit = pads::grid(&snap, 36);
    assert!(lit[0].held && lit[0].rgb[2] > 200, "{:?}", lit[0]);
    assert!(lit[5].rgb[2] > 0 && !lit[5].held);
    ok(&mut w, Command::NoteOff { key: top_left });
    assert_eq!(
        w.snapshot().decks[1].slice_held,
        0,
        "letting go releases it"
    );
    // Back to perform: the top-left pad is deck A's hot cue 1, stored on
    // the first press.
    ok(
        &mut w,
        Command::DjPads(Some(DjPads {
            base: 36,
            modes: [dj_pads::CUES, dj_pads::ROLL],
        })),
    );
    assert!(w.snapshot().decks[0].hot[0].is_none());
    ok(
        &mut w,
        Command::NoteOn {
            key: top_left,
            velocity: 100,
        },
    );
    ok(&mut w, Command::NoteOff { key: top_left });
    assert!(w.snapshot().decks[0].hot[0].is_some(), "hot cue 1 stored");
    ok(&mut w, Command::DjPads(None));
    w.apply(Command::DjControl {
        key: "nonsense".into(),
        value: 1.0,
    });
    assert!(w.snapshot().error.is_some());
    let _ = dj;
    let _ = std::fs::remove_dir_all(&music);
}
