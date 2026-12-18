//! The DJ app in the host: a WAV file becomes a track, a deck plays it,
//! reports its position, and the mixer controls are saved settings.
use rove_runtime::{
    app_host::Host, builtins, cartridge::Cartridge, cartridge_store::Store, dj_app, track_file,
};
use rove_sdk::TARGET;
use std::{fs, path::PathBuf, sync::Arc};

fn wav(rate: u32, channels: u16, frames: usize, hz: f32) -> Vec<u8> {
    let data: Vec<u8> = (0..frames)
        .flat_map(|i| {
            let s = (0.5 * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin() * 32767.0)
                as i16;
            std::iter::repeat_n(s.to_le_bytes(), usize::from(channels)).flatten()
        })
        .collect();
    let block = 2 * channels;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

#[test]
fn a_wav_file_of_any_rate_becomes_a_track_longer_than_a_sample() {
    // 30 s at 44.1 kHz: longer than the sampler's 22 s cap.
    let track = track_file::decode(&wav(44_100, 1, 44_100 * 30, 440.0)).expect("decode");
    assert_eq!(track.rate(), 44_100);
    assert!((track.seconds() - 30.0).abs() < 1e-9);
    let [l, r] = track.frame(25);
    assert_eq!(l, r, "mono plays on both sides");
    assert!(track_file::decode(b"RIFF....WAVEjunk").is_err());
}

#[test]
fn a_deck_in_the_host_plays_a_loaded_track_and_reports_where_it_is() {
    let path = std::env::temp_dir().join(format!("rove-dj-host-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir(&path).expect("dir");
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&path).expect("store");
    let text = include_str!("../../../cartridges/dj.roveapp");
    store
        .install(
            &registry,
            &Cartridge::decode(&registry, text).expect("cartridge"),
        )
        .expect("install");
    let mut host = Host::new().expect("host");
    let dj = host
        .launch(&registry, &store, dj_app::ID, 1)
        .expect("launch");
    let file: PathBuf = path.join("tone.wav");
    fs::write(&file, wav(48_000, 2, 48_000 * 4, 220.0)).expect("write");
    let track = Arc::new(track_file::read(&file).expect("read"));
    assert!(host.load(dj, 0, track).expect("load").is_none());
    assert!(host
        .load(dj, 5, Arc::new(track_file::read(&file).expect("read")))
        .is_err());
    host.set(&registry, dj, "crossfader", 0.0)
        .expect("crossfader");
    assert!(
        host.command(dj, rove_runtime::dj_app::dj::CROSSFADER, 1.0)
            .is_err(),
        "saved controls are not commands"
    );
    host.command(dj, dj_app::command(0, dj_app::dj::PLAY), 1.0)
        .expect("play");
    let n = TARGET.max_frames;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    let mut peak = 0.0f32;
    for _ in 0..375 {
        host.render(&mut l, &mut r).expect("render");
        peak = l.iter().fold(peak, |p, s| p.max(s.abs()));
    }
    assert!(peak > 0.3, "deck A is heard: {peak}");
    let at = host.report(dj, dj_app::dj::POSITION).expect("position");
    assert!((at - 1.0).abs() < 0.01, "one second in: {at}");
    assert_eq!(host.report(dj, dj_app::dj::DURATION), Some(4.0));
    let _ = fs::remove_dir_all(&path);
}
