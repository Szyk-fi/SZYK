use rove_audio::{
    reference_render::StereoRender,
    sample::{self, Sample},
    sample_player::{Mode, SamplePlayer, Zone},
};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn on(key: u8, velocity: u8) -> NoteEvent {
    NoteEvent::On {
        channel: 0,
        key,
        velocity,
    }
}

fn off(key: u8) -> NoteEvent {
    NoteEvent::Off { channel: 0, key }
}

#[test]
fn wav_roundtrip_rejects_truncation_and_duplicate_data() {
    let render =
        StereoRender::from_channels(48000, vec![0.5, -0.5], vec![-0.25, 0.25]).expect("render");
    let mut wav = Vec::new();
    render.write_wav(&mut wav).expect("wav");
    let sound = sample::decode(&wav).expect("decode");
    assert_eq!(sound.rate(), 48000);
    assert!((sound.frames()[0][0] - 0.5).abs() < 0.00004);
    assert!((sound.frames()[0][1] + 0.25).abs() < 0.00004);
    for end in 0..wav.len() {
        assert!(sample::decode(&wav[..end]).is_err());
    }
    let data = wav[36..].to_vec();
    wav.extend(data);
    let size = wav.len() as u32 - 8;
    wav[4..8].copy_from_slice(&size.to_le_bytes());
    assert!(sample::decode(&wav).is_err());
    assert!(Sample::new(48000, vec![[f32::NAN, 0.0]]).is_err());
}

fn player(mode: Mode) -> SamplePlayer {
    let sound = Sample::new(
        48000,
        vec![[0.0, 0.0], [0.25, -0.25], [0.5, -0.5], [0.75, -0.75]],
    )
    .expect("sample");
    let mut zone = Zone::full(0, 60);
    zone.mode = mode;
    zone.attack_ms = 0.0;
    zone.release_ms = 0.0;
    let mut player = SamplePlayer::new(vec![sound], vec![zone]).expect("bank");
    player.prepare(TARGET).expect("prepare");
    player
}

#[test]
fn root_pitch_octave_loop_and_release() {
    let mut p = player(Mode::Gate);
    assert!(p.note(on(60, 127)));
    let (mut l, mut r) = ([0.0; 6], [0.0; 6]);
    p.process(&mut l, &mut r);
    assert_eq!(l, [0.0, 0.25, 0.5, 0.75, 0.0, 0.0]);
    assert_eq!(r, [0.0, -0.25, -0.5, -0.75, 0.0, 0.0]);
    let mut p = player(Mode::Gate);
    assert!(p.note(on(72, 127)));
    l.fill(0.0);
    r.fill(0.0);
    p.process(&mut l, &mut r);
    assert_eq!(l, [0.0, 0.5, 0.0, 0.0, 0.0, 0.0]);
    let mut p = player(Mode::SustainLoop { start: 1, end: 3 });
    assert!(p.note(on(60, 127)));
    l.fill(0.0);
    r.fill(0.0);
    p.process(&mut l, &mut r);
    assert_eq!(l, [0.0, 0.25, 0.5, 0.25, 0.5, 0.25]);
    assert!(p.note(off(60)));
    l.fill(0.0);
    r.fill(0.0);
    p.process(&mut l, &mut r);
    assert_eq!(l, [0.0; 6]);
}

#[test]
fn layered_velocity_zones_and_callback_allocation_free() {
    let sample = Sample::new(48000, vec![[0.25, 0.25]; 256]).expect("sample");
    let mut a = Zone::full(0, 60);
    a.attack_ms = 0.0;
    a.release_ms = 0.0;
    a.pan = -1.0;
    let mut b = a;
    b.pan = 1.0;
    b.velocity_low = 100;
    let mut p = SamplePlayer::new(vec![sample], vec![a, b]).expect("bank");
    p.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let measured = allocation_counter::measure(|| {
        assert!(p.note(on(60, 127)));
        p.process(&mut l, &mut r);
        assert!(p.note(off(60)));
        assert!(p.note(on(60, 64)));
        p.process(&mut l, &mut r);
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    assert_eq!(r, [0.25; 128]);
    assert!(l.iter().all(|v| *v > 0.25));
}
